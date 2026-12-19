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
              LayoutBuilder(
                builder: (context, constraints) {
                  final wide = constraints.maxWidth >= 560;
                  final clearButton = OutlinedButton(
                    onPressed: _sending || !_hasInk ? null : _clear,
                    child: const Text('Wyczyść'),
                  );
                  final cancelButton = OutlinedButton(
                    onPressed: _sending ? null : _cancel,
                    style: OutlinedButton.styleFrom(foregroundColor: kTextSecondary),
                    child: const Text('Anuluj'),
                  );
                  final sendButton = FilledButton(
                    onPressed: _sending || !_hasInk ? null : _send,
                    child: _sending
                        ? const Row(
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: [
                              SizedBox(
                                width: 20,
                                height: 20,
                                child: CircularProgressIndicator(strokeWidth: 2.4, color: Color(0xFF0B0B0D)),
                              ),
                              SizedBox(width: 10),
                              Text('Wysyłanie…'),
                            ],
                          )
                        : const Text('Wyślij'),
                  );
                  if (wide) {
                    return Row(
                      children: [
                        Expanded(child: clearButton),
                        const SizedBox(width: 12),
                        Expanded(child: cancelButton),
                        const SizedBox(width: 12),
                        Expanded(flex: 2, child: sendButton),
                      ],
                    );
                  }
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      sendButton,
                      const SizedBox(height: 8),
                      Row(
                        children: [
                          Expanded(child: clearButton),
                          const SizedBox(width: 8),
                          Expanded(child: cancelButton),
                        ],
                      ),
                    ],
                  );
                },
              ),
            ],
          ),
        ),
      ),
    );
  }
}
