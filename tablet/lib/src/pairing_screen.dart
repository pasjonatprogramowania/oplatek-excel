import 'package:material_ui/material_ui.dart';

import 'connection.dart';
import 'protocol.dart';
import 'qr_scanner_screen.dart';
import 'theme.dart';

/// Ekran parowania: QR lub ręczny adres + token.
class PairingScreen extends StatefulWidget {
  const PairingScreen({super.key, required this.controller});

  final ConnectionController controller;

  @override
  State<PairingScreen> createState() => _PairingScreenState();
}

class _PairingScreenState extends State<PairingScreen> {
  late final TextEditingController _urlController;
  late final TextEditingController _tokenController;
  String? _validationError;

  @override
  void initState() {
    super.initState();
    final config = widget.controller.config;
    _urlController = TextEditingController(text: config?.wsUrl ?? '');
    _tokenController = TextEditingController(text: config?.token ?? '');
  }

  @override
  void dispose() {
    _urlController.dispose();
    _tokenController.dispose();
    super.dispose();
  }

  Future<void> _connect() async {
    setState(() => _validationError = null);
    try {
      final wsUrl = PairingConfig.normalizeWsUrl(_urlController.text);
      final token = _tokenController.text.trim();
      if (token.isEmpty) {
        throw const FormatException('Wklej token parowania z aplikacji desktopowej.');
      }
      await widget.controller.pair(PairingConfig(wsUrl: wsUrl, token: token));
    } on FormatException catch (error) {
      setState(() => _validationError = error.message);
    }
  }

  Future<void> _scan() async {
    final result = await Navigator.of(context).push<PairingConfig>(
      MaterialPageRoute(builder: (_) => const QrScannerScreen()),
    );
    if (result == null || !mounted) {
      return;
    }
    _urlController.text = result.wsUrl;
    _tokenController.text = result.token;
    await widget.controller.pair(result);
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final busy = controller.state == TabletConnectionState.connecting;
    final error = _validationError ?? controller.errorMessage;
    return Scaffold(
      body: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(32),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 560),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const Icon(Icons.draw_outlined, size: 64, color: kAccent),
                const SizedBox(height: 16),
                Text('Katalog opłatka', style: Theme.of(context).textTheme.headlineMedium, textAlign: TextAlign.center),
                const SizedBox(height: 8),
                Text(
                  'Pad do podpisu na tablet. Połącz się z komputerem w tej samej sieci Wi-Fi.',
                  style: Theme.of(context).textTheme.bodyMedium,
                  textAlign: TextAlign.center,
                ),
                const SizedBox(height: 32),
                TextField(
                  controller: _urlController,
                  keyboardType: TextInputType.url,
                  autocorrect: false,
                  decoration: const InputDecoration(
                    labelText: 'Adres komputera',
                    hintText: 'np. 192.168.1.10 (port i ścieżka dodadzą się same)',
                  ),
                ),
                const SizedBox(height: 16),
                TextField(
                  controller: _tokenController,
                  autocorrect: false,
                  enableSuggestions: false,
                  decoration: const InputDecoration(
                    labelText: 'Token parowania',
                    hintText: '64 znaki z kodu QR panelu Połączenie',
                  ),
                ),
                if (error != null) ...[
                  const SizedBox(height: 16),
                  Container(
                    padding: const EdgeInsets.all(14),
                    decoration: BoxDecoration(
                      color: kDanger.withValues(alpha: 0.12),
                      borderRadius: BorderRadius.circular(12),
                      border: Border.all(color: kDanger.withValues(alpha: 0.4)),
                    ),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        const Icon(Icons.error_outline, color: kDanger, size: 22),
                        const SizedBox(width: 10),
                        Expanded(child: Text(error, style: const TextStyle(color: kText, fontSize: 15))),
                      ],
                    ),
                  ),
                ],
                const SizedBox(height: 24),
                FilledButton.icon(
                  onPressed: busy ? null : _connect,
                  icon: busy
                      ? const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2.4, color: Color(0xFF0B0B0D)))
                      : const Icon(Icons.wifi_tethering),
                  label: Text(busy ? 'Łączenie…' : 'Połącz'),
                ),
                const SizedBox(height: 12),
                OutlinedButton.icon(
                  onPressed: busy ? null : _scan,
                  icon: const Icon(Icons.qr_code_scanner),
                  label: const Text('Skanuj kod QR'),
                ),
                const SizedBox(height: 20),
                Text(
                  'Kod QR znajdziesz w aplikacji na komputerze w widoku „Połączenie z tabletem”.',
                  style: Theme.of(context).textTheme.bodyMedium,
                  textAlign: TextAlign.center,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
