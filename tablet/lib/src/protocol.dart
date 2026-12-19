import 'dart:convert';

/// Wersja protokołu (lustrzana wobec protocol/schema.json).
const int protocolVersion = 1;
/// Domyślny port serwera LAN aplikacji desktopowej.
const int defaultLanPort = 8765;

/// Maksymalny rozmiar ramki WebSocket: 2 MiB.
const int maxFrameBytes = 2 * 1024 * 1024;

/// Wiadomości wysyłane przez tablet do desktopu.
sealed class ClientMessage {
  const ClientMessage();

  Map<String, dynamic> toJson();

  String encode() => jsonEncode(toJson());
}

class ClientAuth extends ClientMessage {
  const ClientAuth({required this.token, required this.deviceName, required this.platform});

  final String token;
  final String deviceName;
  final String platform;

  @override
  Map<String, dynamic> toJson() => {
        'type': 'AUTH',
        'token': token,
        'device_name': deviceName,
        'platform': platform,
      };
}

class ClientPing extends ClientMessage {
  const ClientPing();

  @override
  Map<String, dynamic> toJson() => {'type': 'PING'};
}

class ClientPong extends ClientMessage {
  const ClientPong();

  @override
  Map<String, dynamic> toJson() => {'type': 'PONG'};
}

class ClientSignatureSubmitted extends ClientMessage {
  const ClientSignatureSubmitted({
    required this.requestId,
    required this.imagePngBase64,
    required this.width,
    required this.height,
    required this.signedAt,
  });

  final String requestId;
  final String imagePngBase64;
  final int width;
  final int height;
  final String signedAt;

  @override
  Map<String, dynamic> toJson() => {
        'type': 'SIGNATURE_SUBMITTED',
        'request_id': requestId,
        'image_png_base64': imagePngBase64,
        'width': width,
        'height': height,
        'signed_at': signedAt,
      };
}

class ClientSignatureCancelled extends ClientMessage {
  const ClientSignatureCancelled({required this.requestId});

  final String requestId;

  @override
  Map<String, dynamic> toJson() => {'type': 'SIGNATURE_CANCELLED', 'request_id': requestId};
}

/// Wiadomości odbierane z desktopu.
sealed class ServerMessage {
  const ServerMessage();

  /// Parsuje surową ramkę JSON. Nieznane typy są bezpiecznie ignorowane.
  static ServerMessage parse(String raw) {
    final decoded = jsonDecode(raw);
    if (decoded is! Map<String, dynamic>) {
      throw const FormatException('Oczekiwano obiektu JSON.');
    }
    final type = decoded['type'];
    switch (type) {
      case 'AUTH_OK':
        return ServerAuthOk(
          hostName: _asString(decoded['host_name'], 'komputer'),
          protocolVersion: _asInt(decoded['protocol_version'], 0),
        );
      case 'AUTH_ERROR':
        return ServerAuthError(
          code: _asString(decoded['code'], 'unknown'),
          message: _asString(decoded['message'], 'Błąd autoryzacji.'),
        );
      case 'PING':
        return const ServerPing();
      case 'PONG':
        return const ServerPong();
      case 'SIGNATURE_REQUEST':
        return SignatureRequest(
          requestId: _asString(decoded['request_id'], ''),
          recordId: _asString(decoded['record_id'], ''),
          columnId: _asString(decoded['column_id'], ''),
          title: _asString(decoded['title'], 'Prośba o podpis'),
          subtitle: _asString(decoded['subtitle'], ''),
        );
      case 'SIGNATURE_CANCEL_BY_HOST':
        return SignatureCancelByHost(requestId: _asString(decoded['request_id'], ''));
      case 'SIGNATURE_ACK':
        return SignatureAck(
          requestId: _asString(decoded['request_id'], ''),
          ok: decoded['status'] == 'ok',
          message: _asStringOrNull(decoded['message']),
        );
      default:
        return UnknownServerMessage(type: type is String ? type : 'nieznany');
    }
  }
}

String _asString(Object? value, String fallback) => value is String ? value : fallback;

String? _asStringOrNull(Object? value) => value is String ? value : null;

int _asInt(Object? value, int fallback) => value is num ? value.toInt() : fallback;

class ServerAuthOk extends ServerMessage {
  const ServerAuthOk({required this.hostName, required this.protocolVersion});

  final String hostName;
  final int protocolVersion;
}

class ServerAuthError extends ServerMessage {
  const ServerAuthError({required this.code, required this.message});

  final String code;
  final String message;
}

class ServerPing extends ServerMessage {
  const ServerPing();
}

class ServerPong extends ServerMessage {
  const ServerPong();
}

class SignatureRequest extends ServerMessage {
  const SignatureRequest({
    required this.requestId,
    required this.recordId,
    required this.columnId,
    required this.title,
    required this.subtitle,
  });

  final String requestId;
  final String recordId;
  final String columnId;
  final String title;
  final String subtitle;
}

class SignatureCancelByHost extends ServerMessage {
  const SignatureCancelByHost({required this.requestId});

  final String requestId;
}

class SignatureAck extends ServerMessage {
  const SignatureAck({required this.requestId, required this.ok, this.message});

  final String requestId;
  final bool ok;
  final String? message;
}

class UnknownServerMessage extends ServerMessage {
  const UnknownServerMessage({required this.type});

  final String type;
}

/// Dane parowania z kodu QR: {"ws_url","token","host_name"}.
class PairingConfig {
  const PairingConfig({required this.wsUrl, required this.token, this.hostName = ''});

  final String wsUrl;
  final String token;
  final String hostName;

  factory PairingConfig.fromQrJson(String raw) {
    final decoded = jsonDecode(raw);
    if (decoded is! Map<String, dynamic>) {
      throw const FormatException('Kod QR nie zawiera poprawnych danych parowania.');
    }
    final wsUrl = (decoded['ws_url'] as String?)?.trim() ?? '';
    final token = (decoded['token'] as String?)?.trim() ?? '';
    if (wsUrl.isEmpty || token.isEmpty) {
      throw const FormatException('Kod QR nie zawiera adresu serwera lub tokenu.');
    }
    return PairingConfig(wsUrl: wsUrl, token: token, hostName: (decoded['host_name'] as String?) ?? '');
  }

  Map<String, dynamic> toJson() => {'ws_url': wsUrl, 'token': token, 'host_name': hostName};

  /// Waliduje ręcznie wpisany adres (ws:// lub http(s):// zamieniane na ws).
  static String normalizeWsUrl(String input) {
    var value = input.trim();
    if (value.isEmpty) {
      throw const FormatException('Podaj adres komputera.');
    }
    if (value.startsWith('http://')) {
      value = 'ws://${value.substring('http://'.length)}';
    } else if (value.startsWith('https://')) {
      value = 'wss://${value.substring('https://'.length)}';
    } else if (!value.startsWith('ws://') && !value.startsWith('wss://')) {
      value = 'ws://$value';
    }
    var uri = Uri.tryParse(value);
    if (uri == null || uri.host.isEmpty) {
      throw const FormatException('Adres jest nieprawidłowy. Podaj IP komputera, np. 192.168.1.10.');
    }
    if (!uri.hasPort) {
      uri = uri.replace(port: defaultLanPort);
    }
    if (uri.path.isEmpty || uri.path == '/') {
      uri = uri.replace(path: '/ws');
    }
    return uri.toString();
  }
}
