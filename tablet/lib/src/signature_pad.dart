import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

class StrokePoint {
  const StrokePoint(this.offset, this.pressure);

  final Offset offset;
  final double pressure;
}

class SignatureStroke {
  SignatureStroke() : points = <StrokePoint>[];

  final List<StrokePoint> points;

  bool get isNotEmpty => points.isNotEmpty;
}

const Color signatureInk = Color(0xFF111827);

void _drawStrokes(Canvas canvas, List<SignatureStroke> strokes) {
  for (final stroke in strokes) {
    final points = stroke.points;
    if (points.isEmpty) {
      continue;
    }
    final avgPressure = points.fold<double>(0, (sum, p) => sum + p.pressure) / points.length;
    final paint = Paint()
      ..color = signatureInk
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..strokeWidth = 2.4 + 1.8 * avgPressure.clamp(0.0, 1.0);
    if (points.length == 1) {
      canvas.drawCircle(points.first.offset, paint.strokeWidth / 2, paint..style = PaintingStyle.fill);
      continue;
    }
    final path = Path()..moveTo(points.first.offset.dx, points.first.offset.dy);
    for (var i = 1; i < points.length - 1; i++) {
      final current = points[i].offset;
      final next = points[i + 1].offset;
      final mid = Offset((current.dx + next.dx) / 2, (current.dy + next.dy) / 2);
      path.quadraticBezierTo(current.dx, current.dy, mid.dx, mid.dy);
    }
    path.lineTo(points.last.offset.dx, points.last.offset.dy);
    canvas.drawPath(path, paint);
  }
}

class SignaturePainter extends CustomPainter {
  SignaturePainter({required this.strokes, required this.activeStroke});

  final List<SignatureStroke> strokes;
  final SignatureStroke? activeStroke;

  @override
  void paint(Canvas canvas, Size size) {
    final all = [...strokes, ?activeStroke];
    _drawStrokes(canvas, all);
  }

  @override
  bool shouldRepaint(covariant SignaturePainter oldDelegate) => true;
}

/// Płótno podpisu: rysowanie palcem i rysikiem, wygładzanie krzywymi Béziera.
class SignaturePad extends StatefulWidget {
  const SignaturePad({super.key, required this.strokes, required this.onChanged});

  final List<SignatureStroke> strokes;
  final VoidCallback onChanged;

  @override
  State<SignaturePad> createState() => SignaturePadState();
}

class SignaturePadState extends State<SignaturePad> {
  SignatureStroke? _active;
  int? _activePointer;

  @override
  Widget build(BuildContext context) {
    return Listener(
      onPointerDown: (event) {
        if (_activePointer != null) {
          return;
        }
        setState(() {
          _activePointer = event.pointer;
          _active = SignatureStroke()..points.add(StrokePoint(event.localPosition, event.pressure));
        });
      },
      onPointerMove: (event) {
        final active = _active;
        if (active == null || event.pointer != _activePointer) {
          return;
        }
        setState(() {
          active.points.add(StrokePoint(event.localPosition, event.pressure));
        });
      },
      onPointerUp: (event) {
        if (event.pointer == _activePointer) {
          _finishStroke();
        }
      },
      onPointerCancel: (event) {
        if (event.pointer == _activePointer) {
          _finishStroke();
        }
      },
      child: ClipRRect(
        borderRadius: BorderRadius.circular(12),
        child: Container(
          color: const Color(0xFFF7F7FA),
          child: CustomPaint(
            painter: SignaturePainter(strokes: widget.strokes, activeStroke: _active),
            child: const SizedBox.expand(),
          ),
        ),
      ),
    );
  }

  void _finishStroke() {
    final active = _active;
    if (active == null) {
      return;
    }
    setState(() {
      widget.strokes.add(active);
      _active = null;
      _activePointer = null;
    });
    widget.onChanged();
  }
}

/// Eksportuje podpis jako przezroczysty PNG przycięty do granic rysunku.
Future<({Uint8List png, int width, int height})> exportSignaturePng(
  List<SignatureStroke> strokes, {
  double maxWidth = 1024,
  double maxHeight = 4096,
}) async {
  Rect? bounds;
  for (final stroke in strokes) {
    for (final point in stroke.points) {
      final rect = Rect.fromCircle(center: point.offset, radius: 10);
      bounds = bounds == null ? rect : bounds.expandToInclude(rect);
    }
  }
  if (bounds == null || bounds.width < 4 || bounds.height < 4) {
    throw StateError('Podpis jest pusty.');
  }
  bounds = bounds.inflate(12);
  final scale = math.min(3.0, math.min(maxWidth / bounds.width, maxHeight / bounds.height));
  final width = (bounds.width * scale).round().clamp(8, 4096);
  final height = (bounds.height * scale).round().clamp(8, 4096);

  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder);
  canvas.scale(scale);
  canvas.translate(-bounds.left, -bounds.top);
  _drawStrokes(canvas, strokes);
  final picture = recorder.endRecording();
  final image = await picture.toImage(width, height);
  final data = await image.toByteData(format: ui.ImageByteFormat.png);
  if (data == null) {
    throw StateError('Nie udało się wygenerować obrazu podpisu.');
  }
  return (png: data.buffer.asUint8List(), width: width, height: height);
}
