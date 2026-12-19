import 'package:flutter_test/flutter_test.dart';
import 'package:oplatek_tablet/src/app.dart';
import 'package:oplatek_tablet/src/connection.dart';
import 'package:oplatek_tablet/src/notifications.dart';
import 'package:oplatek_tablet/src/protocol.dart';
import 'package:oplatek_tablet/src/storage.dart';

class _FakeNotifications extends NotificationService {}

class _MemoryStorage extends PairingStorage {
  PairingConfig? saved;
  bool wakelock = true;

  @override
  Future<PairingConfig?> load() async => saved;

  @override
  Future<void> save(PairingConfig config) async {
    saved = config;
  }

  @override
  Future<void> clear() async {
    saved = null;
  }

  @override
  Future<bool> loadWakelock() async => wakelock;

  @override
  Future<void> saveWakelock(bool value) async {
    wakelock = value;
  }
}

void main() {
  testWidgets('ekran parowania pokazuje polskie pola i przyciski', (tester) async {
    final controller = ConnectionController(storage: _MemoryStorage(), notifications: _FakeNotifications());
    await tester.pumpWidget(OplatekApp(controller: controller));
    expect(find.text('Katalog opłatka'), findsOneWidget);
    expect(find.text('Adres komputera'), findsOneWidget);
    expect(find.text('Token parowania'), findsOneWidget);
    expect(find.text('Połącz'), findsOneWidget);
    expect(find.text('Skanuj kod QR'), findsOneWidget);
  });

  testWidgets('tryb czuwania po połączeniu', (tester) async {
    final controller = ConnectionController(storage: _MemoryStorage(), notifications: _FakeNotifications())
      ..state = TabletConnectionState.connected
      ..hostName = 'BIURO-PC';
    await tester.pumpWidget(OplatekApp(controller: controller));
    expect(find.text('Połączono z BIURO-PC'), findsOneWidget);
    expect(find.text('Oczekiwanie na prośbę o podpis…'), findsOneWidget);
    expect(find.text('Ekran zawsze włączony'), findsOneWidget);
  });

  testWidgets('prośba o podpis otwiera pad podpisu', (tester) async {
    final controller = ConnectionController(storage: _MemoryStorage(), notifications: _FakeNotifications())
      ..state = TabletConnectionState.connected
      ..hostName = 'BIURO-PC'
      ..pendingRequest = const SignatureRequest(
        requestId: 'r1',
        recordId: 'rec1',
        columnId: 'podpis',
        title: 'Podpis dla: Jan Kowalski',
        subtitle: 'Ile: 2',
      );
    await tester.pumpWidget(OplatekApp(controller: controller));
    expect(find.text('Podpis dla: Jan Kowalski'), findsOneWidget);
    expect(find.text('Ile: 2'), findsOneWidget);
    expect(find.text('Wyczyść'), findsOneWidget);
    expect(find.text('Anuluj'), findsOneWidget);
    expect(find.text('Wyślij'), findsOneWidget);
    expect(find.text('Podpisz się palcem lub rysikiem'), findsOneWidget);
  });
}
