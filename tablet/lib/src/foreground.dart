import 'dart:io';

import 'package:flutter/services.dart';

/// Utrzymuje połączenie sieciowe w tle na Androidzie (Foreground Service).
class ForegroundServiceBridge {
  static const MethodChannel _channel = MethodChannel('pl.oplatek/foreground');

  Future<void> start() async {
    if (!Platform.isAndroid) {
      return;
    }
    try {
      await _channel.invokeMethod<bool>('start');
    } on PlatformException {
      // Usługa może być niedostępna w wersji debug bez uprawnień systemowych.
    } on MissingPluginException {
      // Brak natywnej implementacji (np. testy widgetów).
    }
  }

  Future<void> stop() async {
    if (!Platform.isAndroid) {
      return;
    }
    try {
      await _channel.invokeMethod<bool>('stop');
    } on PlatformException {
      // ignorujemy
    } on MissingPluginException {
      // ignorujemy
    }
  }
}
