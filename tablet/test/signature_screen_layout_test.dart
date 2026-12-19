import 'dart:ui' show Size;

import 'package:flutter_test/flutter_test.dart';
import 'package:oplatek_tablet/src/app.dart';
import 'package:oplatek_tablet/src/connection.dart';
import 'package:oplatek_tablet/src/protocol.dart';

import 'test_helpers.dart';

ConnectionController _controllerWithRequest() {
  return ConnectionController(storage: MemoryPairingStorage(), notifications: FakeNotifications())
    ..state = TabletConnectionState.connected
    ..hostName = 'BIURO-PC'
    ..pendingRequest = const SignatureRequest(
      requestId: 'r1',
      recordId: 'rec1',
      columnId: 'podpis',
      title: 'Podpis dla: Jan Kowalski',
      subtitle: 'Ile: 2',
    );
}

void main() {
  Future<void> expectLabelsOnOneLine(WidgetTester tester, Size size) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(OplatekApp(controller: _controllerWithRequest()));
    await tester.pumpAndSettle();
    for (final label in ['Wyczyść', 'Anuluj', 'Wyślij']) {
      final textSize = tester.getSize(find.text(label));
      expect(textSize.height, lessThan(30), reason: 'Etykieta „$label” zawija się: $textSize (ekran $size)');
    }
  }

  testWidgets('przyciski podpisu mieszczą etykiety w jednej linii na wąskim ekranie (telefon/portret)', (tester) async {
    await expectLabelsOnOneLine(tester, const Size(411, 731));
  });

  testWidgets('przyciski podpisu mieszczą etykiety w jednej linii na tablecie (poziomo)', (tester) async {
    await expectLabelsOnOneLine(tester, const Size(1280, 800));
  });
}
