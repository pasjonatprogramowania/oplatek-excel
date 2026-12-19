import 'package:material_ui/material_ui.dart';

import 'src/app.dart';
import 'src/connection.dart';
import 'src/notifications.dart';
import 'src/storage.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final notifications = NotificationService();
  await notifications.init();
  final controller = ConnectionController(storage: PairingStorage(), notifications: notifications);
  await controller.init();
  runApp(OplatekApp(controller: controller));
}
