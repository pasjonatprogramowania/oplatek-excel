import 'package:material_ui/material_ui.dart';

import 'connection.dart';
import 'protocol.dart';
import 'signature_pad.dart';
import 'theme.dart';

/// Pełnoekranowy pad podpisu dla aktywnego żądania z desktopu.
class SignatureScreen extends StatefulWidget {
  const SignatureScreen({super.key, required this.controller, required this.request});

  final ConnectionController controller;
  final SignatureRequest request;

  @override
  State<SignatureScreen> createState() => _SignatureScreenState();
}

class _SignatureScreenState extends State<SignatureScreen> {
  final List<SignatureStroke> _strokes = [];
  bool _sending = false;

  bool get _hasInk => _strokes.any((stroke) => stroke.isNotEmpty);

  Future<void> _send() async {
    if (_strokes.isEmpty || _sending) {
      return;
    }
    setState(() => _sending = true);
    try {
      final exported = await exportSignaturePng(_strokes);
      final ack = await widget.controller.submitSignature(
        png: exported.png,
        width: exported.width,
        height: exported.height,
      );
      if (!mounted) {
        return;
      }
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(ack.ok ? 'Wysłano! Podpis zapisany na komputerze.' : 'Komputer odrzucił podpis.'),
          backgroundColor: ack.ok ? const Color(0xFF123B2C) : const Color(0xFF3B1515),
        ),
      );
      if (ack.ok) {
        widget.controller.dismissRequest();
      }
    } catch (error) {
      if (!mounted) {
        return;
      }
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(error is SignatureException ? error.message : 'Nie udało się wysłać podpisu: $error')),
      );
    } finally {
      if (mounted) {
        setState(() => _sending = false);
      }
    }
  }

  void _clear() {
    setState(_strokes.clear);
  }

  void _cancel() {
    widget.controller.cancelPending();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  const Icon(Icons.draw_outlined, color: kAccent, size: 30),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(widget.request.title, style: Theme.of(context).textTheme.titleMedium, overflow: TextOverflow.ellipsis),
                        if (widget.request.subtitle.isNotEmpty)
                          Text(widget.request.subtitle, style: Theme.of(context).textTheme.bodyMedium, overflow: TextOverflow.ellipsis),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 16),
              Expanded(
                child: Stack(
                  children: [
                    Positioned.fill(
                      child: SignaturePad(
                        strokes: _strokes,
                        onChanged: () => setState(() {}),
                      ),
                    ),
                    if (!_hasInk)
                      const IgnorePointer(
                        child: Center(
                          child: Text(
                            'Podpisz się palcem lub rysikiem',
                            style: TextStyle(color: Color(0xFF9A9AA6), fontSize: 18),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
              const SizedBox(height: 16),
              Row(
                children: [
                  Expanded(
                    child: OutlinedButton.icon(
                      onPressed: _sending || !_hasInk ? null : _clear,
                      icon: const Icon(Icons.restart_alt),
                      label: const Text('Wyczyść'),
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: OutlinedButton.icon(
                      onPressed: _sending ? null : _cancel,
                      style: OutlinedButton.styleFrom(foregroundColor: kTextSecondary),
                      icon: const Icon(Icons.close),
                      label: const Text('Anuluj'),
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    flex: 2,
                    child: FilledButton.icon(
                      onPressed: _sending || !_hasInk ? null : _send,
                      icon: _sending
                          ? const SizedBox(
                              width: 20,
                              height: 20,
                              child: CircularProgressIndicator(strokeWidth: 2.4, color: Color(0xFF0B0B0D)),
                            )
                          : const Icon(Icons.send),
                      label: Text(_sending ? 'Wysyłanie…' : 'Wyślij'),
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
