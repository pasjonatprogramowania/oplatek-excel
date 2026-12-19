import 'package:oplatek_tablet/src/notifications.dart';
import 'package:oplatek_tablet/src/protocol.dart';
import 'package:oplatek_tablet/src/storage.dart';

/// Pamięciowa implementacja storage dla testów (bez SharedPreferences).
class MemoryPairingStorage extends PairingStorage {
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

/// Powiadomienia bez pluginów platformowych.
class FakeNotifications extends NotificationService {}
