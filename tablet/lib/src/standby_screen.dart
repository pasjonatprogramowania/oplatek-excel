import 'package:material_ui/material_ui.dart';

import 'connection.dart';
import 'theme.dart';

/// Tryb czuwania: połączono, oczekiwanie na prośbę o podpis.
class StandbyScreen extends StatelessWidget {
  const StandbyScreen({super.key, required this.controller});

  final ConnectionController controller;

  @override
  Widget build(BuildContext context) {
    final host = controller.hostName ?? controller.config?.hostName ?? 'komputer';
    return Scaffold(
      body: SafeArea(
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(32),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 640),
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: [
                      Container(
                        width: 12,
                        height: 12,
                        decoration: const BoxDecoration(color: kSuccess, shape: BoxShape.circle),
                      ),
                      const SizedBox(width: 10),
                      Flexible(
                        child: Text(
                          'Połączono z $host',
                          style: Theme.of(context).textTheme.headlineSmall,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  Text(
                    'Oczekiwanie na prośbę o podpis…',
                    style: Theme.of(context).textTheme.bodyLarge?.copyWith(color: kTextSecondary),
                    textAlign: TextAlign.center,
                  ),
                  const SizedBox(height: 48),
                  const Card(
                    child: Padding(
                      padding: EdgeInsets.symmetric(vertical: 56, horizontal: 32),
                      child: Column(
                        children: [
                          Icon(Icons.edit_note_outlined, size: 88, color: kAccent),
                          SizedBox(height: 20),
                          Text(
                            'Tablet jest gotowy do podpisu.',
                            style: TextStyle(fontSize: 20, fontWeight: FontWeight.w600, color: kText),
                            textAlign: TextAlign.center,
                          ),
                          SizedBox(height: 8),
                          Text(
                            'Gdy na komputerze klikniesz „Poproś o podpis”, ten ekran otworzy pad podpisu.',
                            style: TextStyle(fontSize: 15, color: kTextSecondary, height: 1.4),
                            textAlign: TextAlign.center,
                          ),
                        ],
                      ),
                    ),
                  ),
                  const SizedBox(height: 32),
                  SwitchListTile.adaptive(
                    value: controller.wakelockEnabled,
                    onChanged: (value) => controller.setWakelock(value),
                    title: const Text('Ekran zawsze włączony'),
                    subtitle: const Text('Blokuje usypianie tabletu w trakcie wydawania opłatka.'),
                    contentPadding: EdgeInsets.zero,
                  ),
                  const SizedBox(height: 8),
                  Container(
                    padding: const EdgeInsets.all(14),
                    decoration: BoxDecoration(
                      color: kSurface,
                      borderRadius: BorderRadius.circular(12),
                      border: Border.all(color: const Color(0xFF2A2A33)),
                    ),
                    child: const Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Icon(Icons.info_outline, size: 20, color: kTextSecondary),
                        SizedBox(width: 10),
                        Expanded(
                          child: Text(
                            'Ograniczenie systemu: gdy aplikacja jest w tle, iPad (iOS) może wstrzymać połączenie sieciowe. Trzymaj ten ekran otwarty podczas wydawania. Android utrzymuje połączenie przez usługę pierwszoplanową.',
                            style: TextStyle(fontSize: 14, color: kTextSecondary, height: 1.4),
                          ),
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(height: 24),
                  OutlinedButton.icon(
                    onPressed: controller.forgetPairing,
                    icon: const Icon(Icons.link_off),
                    label: const Text('Rozłącz i zapomnij parowanie'),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
