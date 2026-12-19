import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:oplatek_tablet/src/protocol.dart';

void main() {
  group('PairingConfig', () {
    test('parsuje JSON z kodu QR', () {
      final config = PairingConfig.fromQrJson(
        jsonEncode({'ws_url': 'ws://192.168.1.20:8765/ws', 'token': 'abc', 'host_name': 'BIURO-PC'}),
      );
      expect(config.wsUrl, 'ws://192.168.1.20:8765/ws');
      expect(config.token, 'abc');
      expect(config.hostName, 'BIURO-PC');
    });

    test('odrzuca niepełne dane QR', () {
      expect(() => PairingConfig.fromQrJson('{"token":"x"}'), throwsFormatException);
      expect(() => PairingConfig.fromQrJson('nie-json'), throwsFormatException);
    });

    test('normalizuje ręcznie wpisany adres', () {
      expect(PairingConfig.normalizeWsUrl('192.168.1.10:8765'), 'ws://192.168.1.10:8765/ws');
      expect(PairingConfig.normalizeWsUrl('192.168.1.10'), 'ws://192.168.1.10:8765/ws');
      expect(PairingConfig.normalizeWsUrl('192.168.1.10:9000'), 'ws://192.168.1.10:9000/ws');
      expect(PairingConfig.normalizeWsUrl('ws://192.168.1.10:8765/ws'), 'ws://192.168.1.10:8765/ws');
      expect(PairingConfig.normalizeWsUrl('http://192.168.1.10:8765/'), 'ws://192.168.1.10:8765/ws');
      expect(() => PairingConfig.normalizeWsUrl('   '), throwsFormatException);
    });
  });

  group('ServerMessage.parse', () {
    test('AUTH_OK', () {
      final message = ServerMessage.parse('{"type":"AUTH_OK","host_name":"BIURO-PC","protocol_version":1}');
      expect(message, isA<ServerAuthOk>());
      final ok = message as ServerAuthOk;
      expect(ok.hostName, 'BIURO-PC');
      expect(ok.protocolVersion, protocolVersion);
    });

    test('AUTH_ERROR', () {
      final message = ServerMessage.parse('{"type":"AUTH_ERROR","code":"invalid_token","message":"Zły token"}');
      expect((message as ServerAuthError).code, 'invalid_token');
      expect(message.message, 'Zły token');
    });

    test('SIGNATURE_REQUEST z polskimi znakami', () {
      final raw = jsonEncode({
        'type': 'SIGNATURE_REQUEST',
        'request_id': 'req-1',
        'record_id': 'rec-1',
        'column_id': 'podpis',
        'title': 'Podpis dla: Żaneta Łęcka',
        'subtitle': 'Ile: 2 · Kiedy: 2026-12-19',
      });
      final request = ServerMessage.parse(raw) as SignatureRequest;
      expect(request.requestId, 'req-1');
      expect(request.title, contains('Żaneta Łęcka'));
      expect(request.subtitle, contains('·'));
    });

    test('SIGNATURE_ACK ok i błąd', () {
      final ok = ServerMessage.parse('{"type":"SIGNATURE_ACK","request_id":"r1","status":"ok"}') as SignatureAck;
      expect(ok.ok, isTrue);
      expect(ok.message, isNull);
      final error = ServerMessage.parse(
        '{"type":"SIGNATURE_ACK","request_id":"r1","status":"error","message":"Brak żądania"}',
      ) as SignatureAck;
      expect(error.ok, isFalse);
      expect(error.message, 'Brak żądania');
    });

    test('PING/PONG, anulowanie i nieznany typ', () {
      expect(ServerMessage.parse('{"type":"PING"}'), isA<ServerPing>());
      expect(ServerMessage.parse('{"type":"PONG"}'), isA<ServerPong>());
      final cancel = ServerMessage.parse('{"type":"SIGNATURE_CANCEL_BY_HOST","request_id":"r9"}') as SignatureCancelByHost;
      expect(cancel.requestId, 'r9');
      expect(ServerMessage.parse('{"type":"COŚ_NOWEGO"}'), isA<UnknownServerMessage>());
    });
  });

  group('ClientMessage.toJson', () {
    test('AUTH', () {
      final json = const ClientAuth(token: 't', deviceName: 'Tablet', platform: 'android').toJson();
      expect(json, {'type': 'AUTH', 'token': 't', 'device_name': 'Tablet', 'platform': 'android'});
    });

    test('SIGNATURE_SUBMITTED', () {
      final json = const ClientSignatureSubmitted(
        requestId: 'r1',
        imagePngBase64: 'iVBORw0KGgo=',
        width: 640,
        height: 220,
        signedAt: '2026-12-19T14:30:00Z',
      ).toJson();
      expect(json['type'], 'SIGNATURE_SUBMITTED');
      expect(json['request_id'], 'r1');
      expect(json['width'], 640);
      expect(json['signed_at'], '2026-12-19T14:30:00Z');
    });

    test('PING, PONG i anulowanie', () {
      expect(const ClientPing().toJson(), {'type': 'PING'});
      expect(const ClientPong().toJson(), {'type': 'PONG'});
      expect(const ClientSignatureCancelled(requestId: 'r2').toJson(), {'type': 'SIGNATURE_CANCELLED', 'request_id': 'r2'});
    });
  });
}
