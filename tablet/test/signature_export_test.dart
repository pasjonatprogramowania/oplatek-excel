import 'package:flutter_test/flutter_test.dart';
import 'package:oplatek_tablet/src/signature_pad.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('eksport przycina do granic rysunku, skaluje do maks. 1024 px i daje PNG', () async {
    final strokes = [
      SignatureStroke()
        ..points.addAll([
          const StrokePoint(Offset(100, 100), 0.4),
          const StrokePoint(Offset(300, 140), 0.6),
          const StrokePoint(Offset(500, 120), 0.5),
        ]),
    ];
    final exported = await exportSignaturePng(strokes);
    expect(exported.png.length, greaterThan(200));
    expect(exported.png.sublist(0, 8), [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
    expect(exported.width, lessThanOrEqualTo(1024));
    expect(exported.width, greaterThan(100));
    expect(exported.height, greaterThan(0));
    // Przezroczysty PNG: kanał alfa (typ koloru RGBA = 6 w nagłówku IHDR).
    expect(exported.png[25], 6);
  });

  test('pusty podpis zgłasza czytelny błąd', () async {
    expect(() => exportSignaturePng([SignatureStroke()]), throwsStateError);
    expect(() => exportSignaturePng([]), throwsStateError);
  });
}
