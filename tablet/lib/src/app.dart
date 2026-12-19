import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wakelock_plus/wakelock_plus.dart';

import 'connection.dart';
import 'pairing_screen.dart';
import 'signature_screen.dart';
import 'standby_screen.dart';
import 'theme.dart';

/// Główny widget aplikacji: decyduje, który ekran pokazać.
class OplatekApp extends StatefulWidget {
  const OplatekApp({super.key, required this.controller});

  final ConnectionController controller;

  @override
  State<OplatekApp> createState() => _OplatekAppState();
}

class _OplatekAppState extends State<OplatekApp> with WidgetsBindingObserver {
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    widget.controller.addListener(_syncWakelock);
    widget.controller.appInForeground = true;
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    widget.controller.appInForeground = state == AppLifecycleState.resumed;
  }

  void _syncWakelock() {
    final controller = widget.controller;
    final shouldKeepAwake = controller.connected && controller.wakelockEnabled;
    try {
      if (shouldKeepAwake) {
        WakelockPlus.enable().catchError((Object _) {});
      } else {
        WakelockPlus.disable().catchError((Object _) {});
      }
    } catch (_) {
      // Brak implementacji platformy (np. testy widgetów).
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    widget.controller.removeListener(_syncWakelock);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Oplatek — pad do podpisu',
      debugShowCheckedModeBanner: false,
      theme: buildTabletTheme(),
      home: ListenableBuilder(
        listenable: widget.controller,
        builder: (context, _) {
          final controller = widget.controller;
          final request = controller.pendingRequest;
          final Widget screen;
          if (request != null) {
            screen = SignatureScreen(key: ValueKey(request.requestId), controller: controller, request: request);
          } else if (controller.connected) {
            screen = StandbyScreen(controller: controller);
          } else {
            screen = PairingScreen(controller: controller);
          }
          if (kDebugMode) {
            return AnimatedSwitcher(duration: const Duration(milliseconds: 220), child: screen);
          }
          return AnimatedSwitcher(duration: const Duration(milliseconds: 220), child: screen);
        },
      ),
    );
  }
}
