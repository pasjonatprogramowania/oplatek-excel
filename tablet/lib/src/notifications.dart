import 'package:flutter_local_notifications/flutter_local_notifications.dart';

/// Powiadomienia lokalne o prośbie o podpis (gdy aplikacja jest w tle).
class NotificationService {
  NotificationService();

  final FlutterLocalNotificationsPlugin _plugin = FlutterLocalNotificationsPlugin();
  bool _initialized = false;
  void Function(String? payload)? onNotificationTap;

  static const _channelId = 'signature_requests';
  static const _channelName = 'Prośby o podpis';
  static const _channelDescription = 'Powiadomienia o oczekującym podpisie z komputera';

  Future<void> init() async {
    if (_initialized) {
      return;
    }
    const androidSettings = AndroidInitializationSettings('@mipmap/ic_launcher');
    const darwinSettings = DarwinInitializationSettings(
      requestAlertPermission: true,
      requestBadgePermission: false,
      requestSoundPermission: true,
    );
    const settings = InitializationSettings(android: androidSettings, iOS: darwinSettings);
    await _plugin.initialize(
      settings: settings,
      onDidReceiveNotificationResponse: (response) => onNotificationTap?.call(response.payload),
    );
    _initialized = true;
  }

  Future<void> requestPermissions() async {
    await init();
    final android = _plugin.resolvePlatformSpecificImplementation<AndroidFlutterLocalNotificationsPlugin>();
    await android?.requestNotificationsPermission();
    final ios = _plugin.resolvePlatformSpecificImplementation<IOSFlutterLocalNotificationsPlugin>();
    await ios?.requestPermissions(alert: true, badge: false, sound: true);
  }

  Future<void> showSignatureRequest({required String title, required String body, required String requestId}) async {
    await init();
    const details = NotificationDetails(
      android: AndroidNotificationDetails(
        _channelId,
        _channelName,
        channelDescription: _channelDescription,
        importance: Importance.max,
        priority: Priority.high,
        category: AndroidNotificationCategory.call,
        fullScreenIntent: true,
        ongoing: false,
        autoCancel: true,
      ),
      iOS: DarwinNotificationDetails(presentAlert: true, presentSound: true),
    );
    await _plugin.show(
      id: requestId.hashCode & 0x7fffffff,
      title: title,
      body: body,
      notificationDetails: details,
      payload: requestId,
    );
  }

  Future<void> cancelAll() async {
    await _plugin.cancelAll();
  }
}
