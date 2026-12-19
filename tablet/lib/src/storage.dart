import 'package:shared_preferences/shared_preferences.dart';

import 'protocol.dart';

/// Trwałe zapamiętanie ostatniego połączenia i ustawień na tablecie.
class PairingStorage {
  static const _keyWsUrl = 'pairing_ws_url';
  static const _keyToken = 'pairing_token';
  static const _keyHostName = 'pairing_host_name';
  static const _keyWakelock = 'wakelock_enabled';

  Future<PairingConfig?> load() async {
    final prefs = await SharedPreferences.getInstance();
    final wsUrl = prefs.getString(_keyWsUrl);
    final token = prefs.getString(_keyToken);
    if (wsUrl == null || wsUrl.isEmpty || token == null || token.isEmpty) {
      return null;
    }
    return PairingConfig(wsUrl: wsUrl, token: token, hostName: prefs.getString(_keyHostName) ?? '');
  }

  Future<void> save(PairingConfig config) async {
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(_keyWsUrl, config.wsUrl);
    await prefs.setString(_keyToken, config.token);
    await prefs.setString(_keyHostName, config.hostName);
  }

  Future<void> clear() async {
    final prefs = await SharedPreferences.getInstance();
    await prefs.remove(_keyWsUrl);
    await prefs.remove(_keyToken);
    await prefs.remove(_keyHostName);
  }

  Future<bool> loadWakelock() async {
    final prefs = await SharedPreferences.getInstance();
    return prefs.getBool(_keyWakelock) ?? true;
  }

  Future<void> saveWakelock(bool value) async {
    final prefs = await SharedPreferences.getInstance();
    await prefs.setBool(_keyWakelock, value);
  }
}
