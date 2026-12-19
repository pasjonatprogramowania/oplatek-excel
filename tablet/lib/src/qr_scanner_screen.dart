import 'package:material_ui/material_ui.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import 'protocol.dart';

/// Skaner kodu QR parowania.
class QrScannerScreen extends StatefulWidget {
  const QrScannerScreen({super.key});

  @override
  State<QrScannerScreen> createState() => _QrScannerScreenState();
}

class _QrScannerScreenState extends State<QrScannerScreen> {
  final MobileScannerController _controller = MobileScannerController(formats: const [BarcodeFormat.qrCode]);
  bool _handled = false;

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _onDetect(BarcodeCapture capture) {
    if (_handled) {
      return;
    }
    String? raw;
    for (final barcode in capture.barcodes) {
      final value = barcode.rawValue;
      if (value != null && value.isNotEmpty) {
        raw = value;
        break;
      }
    }
    if (raw == null) {
      return;
    }
    try {
      final config = PairingConfig.fromQrJson(raw);
      _handled = true;
      Navigator.of(context).pop(config);
    } on FormatException catch (error) {
      _handled = true;
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(error.message)));
      Future<void>.delayed(const Duration(seconds: 2), () {
        if (mounted) {
          _handled = false;
        }
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('Skanuj kod QR'),
        actions: [
          IconButton(
            tooltip: 'Latarka',
            onPressed: () => _controller.toggleTorch(),
            icon: const Icon(Icons.flashlight_on_outlined),
          ),
        ],
      ),
      body: Stack(
        children: [
          MobileScanner(controller: _controller, onDetect: _onDetect),
          Align(
            alignment: Alignment.bottomCenter,
            child: Container(
              margin: const EdgeInsets.all(24),
              padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 14),
              decoration: BoxDecoration(color: const Color(0xCC0B0B0D), borderRadius: BorderRadius.circular(12)),
              child: const Text(
                'Skieruj kamerę na kod QR z panelu „Połączenie z tabletem” na komputerze.',
                textAlign: TextAlign.center,
                style: TextStyle(color: Color(0xFFF2F2F5), fontSize: 15),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
