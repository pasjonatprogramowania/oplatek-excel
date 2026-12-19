import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

import 'foreground.dart';
import 'notifications.dart';
import 'protocol.dart';
import 'storage.dart';

enum TabletConnectionState { disconnected, connecting, connected, error }

/// Zarządza połączeniem WebSocket z desktopem: parowanie, backoff, heartbeat, żądania podpisu.
class ConnectionController extends ChangeNotifier {
  ConnectionController({required this.storage, required this.notifications, ForegroundServiceBridge? foreground})
      : _foreground = foreground ?? ForegroundServiceBridge();

  final PairingStorage storage;
  final NotificationService notifications;
  final ForegroundServiceBridge _foreground;

  PairingConfig? config;
  TabletConnectionState state = TabletConnectionState.disconnected;
  String? hostName;
  String? errorMessage;
  SignatureRequest? pendingRequest;
  bool wakelockEnabled = true;
  bool appInForeground = true;

  WebSocketChannel? _channel;
  StreamSubscription<dynamic>? _subscription;
  Timer? _pingTimer;
  Timer? _reconnectTimer;
  int _retry = 0;
  Completer<SignatureAck>? _ackCompleter;
  String? _ackRequestId;
  DateTime _lastFrameAt = DateTime.now();
  bool _disposed = false;

  bool get connected => state == TabletConnectionState.connected;

  Future<void> init() async {
    wakelockEnabled = await storage.loadWakelock();
    final saved = await storage.load();
    if (saved != null) {
      config = saved;
      unawaited(connect(saved));
    }
  }

  Future<void> pair(PairingConfig newConfig) async {
    await storage.save(newConfig);
    config = newConfig;
    await connect(newConfig);
  }

  Future<void> connect(PairingConfig target) async {
    _reconnectTimer?.cancel();
    await _closeSocket();
    config = target;
    state = TabletConnectionState.connecting;
    errorMessage = null;
    notifyListeners();
    try {
      final channel = WebSocketChannel.connect(Uri.parse(target.wsUrl));
      _channel = channel;
      _lastFrameAt = DateTime.now();
      _subscription = channel.stream.listen(
        _onData,
        onError: (Object error) => _onDisconnected('Błąd połączenia: $error'),
        onDone: () => _onDisconnected('Połączenie z komputerem zostało zamknięte.'),
        cancelOnError: true,
      );
      _send(ClientAuth(
        token: target.token,
        deviceName: defaultTargetPlatform == TargetPlatform.iOS ? 'Tablet iPad' : 'Tablet Android',
        platform: defaultTargetPlatform == TargetPlatform.iOS ? 'ios' : 'android',
      ));
    } catch (error) {
      _onDisconnected('Nie można połączyć się z serwerem: $error');
    }
  }

  void _send(ClientMessage message) {
    final channel = _channel;
    if (channel == null) {
      return;
    }
    channel.sink.add(message.encode());
  }

  void _onData(dynamic raw) {
    _lastFrameAt = DateTime.now();
    if (raw is! String) {
      return;
    }
    final ServerMessage message;
    try {
      message = ServerMessage.parse(raw);
    } on FormatException {
      return;
    }
    switch (message) {
      case ServerAuthOk():
        state = TabletConnectionState.connected;
        hostName = message.hostName;
        errorMessage = null;
        _retry = 0;
        _startHeartbeat();
        unawaited(_foreground.start());
        notifyListeners();
      case ServerAuthError():
        errorMessage = message.message;
        state = TabletConnectionState.error;
        notifyListeners();
        unawaited(_closeSocket());
      case ServerPing():
        _send(const ClientPong());
      case ServerPong():
        break;
      case SignatureRequest():
        pendingRequest = message;
        notifyListeners();
        if (!appInForeground) {
          unawaited(notifications.showSignatureRequest(
            title: message.title,
            body: message.subtitle.isEmpty ? 'Tablet: stuknij, aby podpisać.' : message.subtitle,
            requestId: message.requestId,
          ));
        }
      case SignatureCancelByHost():
        if (pendingRequest?.requestId == message.requestId) {
          pendingRequest = null;
          _ackCompleter?.completeError(const SignatureException('Komputer anulował prośbę o podpis.'));
          _ackCompleter = null;
          _ackRequestId = null;
          unawaited(notifications.cancelAll());
          notifyListeners();
        }
      case SignatureAck():
        if (_ackRequestId != null && message.requestId != _ackRequestId) {
          break;
        }
        final completer = _ackCompleter;
        _ackCompleter = null;
        _ackRequestId = null;
        if (completer != null && !completer.isCompleted) {
          completer.complete(message);
        }
        if (message.ok && pendingRequest?.requestId == message.requestId) {
          pendingRequest = null;
          notifyListeners();
        }
      case UnknownServerMessage():
        break;
    }
  }

  void _startHeartbeat() {
    _pingTimer?.cancel();
    _pingTimer = Timer.periodic(const Duration(seconds: 10), (_) {
      if (DateTime.now().difference(_lastFrameAt) > const Duration(seconds: 30)) {
        _onDisconnected('Przekroczono czas oczekiwania na odpowiedź komputera.');
        return;
      }
      _send(const ClientPing());
    });
  }

  void _onDisconnected(String? message) {
    _pingTimer?.cancel();
    _subscription?.cancel();
    _subscription = null;
    unawaited(_channel?.sink.close());
    _channel = null;
    unawaited(_foreground.stop());
    if (state != TabletConnectionState.error && message != null) {
      errorMessage = message;
    }
    state = config == null ? TabletConnectionState.disconnected : TabletConnectionState.error;
    pendingRequest = null;
    final completer = _ackCompleter;
    _ackCompleter = null;
    _ackRequestId = null;
    if (completer != null && !completer.isCompleted) {
      completer.completeError(const SignatureException('Utracono połączenie z komputerem.'));
    }
    notifyListeners();
    _scheduleReconnect();
  }

  void _scheduleReconnect() {
    if (_disposed || config == null) {
      return;
    }
    _reconnectTimer?.cancel();
    final delay = Duration(seconds: (1 << _retry).clamp(1, 30));
    _retry = (_retry + 1).clamp(0, 5);
    _reconnectTimer = Timer(delay, () {
      final target = config;
      if (target != null && !_disposed) {
        unawaited(connect(target));
      }
    });
  }

  Future<void> _closeSocket() async {
    _pingTimer?.cancel();
    _pingTimer = null;
    await _subscription?.cancel();
    _subscription = null;
    final channel = _channel;
    _channel = null;
    if (channel != null) {
      try {
        await channel.sink.close();
      } catch (_) {
        // gniazdo mogło już być zamknięte
      }
    }
  }

  /// Wysyła podpis i czeka na potwierdzenie SIGNATURE_ACK.
  Future<SignatureAck> submitSignature({
    required Uint8List png,
    required int width,
    required int height,
  }) async {
    final request = pendingRequest;
    if (request == null) {
      throw const SignatureException('Brak aktywnej prośby o podpis.');
    }
    if (png.lengthInBytes > maxFrameBytes ~/ 2) {
      throw const SignatureException('Podpis jest zbyt duży. Spróbuj podpisać się krótszym ruchem.');
    }
    final completer = Completer<SignatureAck>();
    _ackCompleter = completer;
    _ackRequestId = request.requestId;
    _send(ClientSignatureSubmitted(
      requestId: request.requestId,
      imagePngBase64: base64Encode(png),
      width: width,
      height: height,
      signedAt: DateTime.now().toUtc().toIso8601String(),
    ));
    final ack = await completer.future.timeout(
      const Duration(seconds: 20),
      onTimeout: () {
        if (identical(_ackCompleter, completer)) {
          _ackCompleter = null;
          _ackRequestId = null;
        }
        throw const SignatureException('Komputer nie potwierdził podpisu. Spróbuj ponownie.');
      },
    );
    if (!ack.ok) {
      throw SignatureException(ack.message ?? 'Komputer odrzucił podpis.');
    }
    await notifications.cancelAll();
    return ack;
  }

  /// Anulowanie prośby przez tablet.
  void cancelPending() {
    final request = pendingRequest;
    if (request != null) {
      _send(ClientSignatureCancelled(requestId: request.requestId));
      pendingRequest = null;
      unawaited(notifications.cancelAll());
      notifyListeners();
    }
  }

  void dismissRequest() {
    pendingRequest = null;
    unawaited(notifications.cancelAll());
    notifyListeners();
  }

  Future<void> setWakelock(bool value) async {
    wakelockEnabled = value;
    await storage.saveWakelock(value);
    notifyListeners();
  }

  Future<void> forgetPairing() async {
    _reconnectTimer?.cancel();
    await _closeSocket();
    unawaited(_foreground.stop());
    await storage.clear();
    config = null;
    hostName = null;
    state = TabletConnectionState.disconnected;
    pendingRequest = null;
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _reconnectTimer?.cancel();
    _pingTimer?.cancel();
    _subscription?.cancel();
    _channel?.sink.close();
    unawaited(_foreground.stop());
    super.dispose();
  }
}

class SignatureException implements Exception {
  const SignatureException(this.message);

  final String message;

  @override
  String toString() => message;
}
