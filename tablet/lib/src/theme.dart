import 'package:material_ui/material_ui.dart';

/// Paleta aplikacji: ciemne tło, jeden akcent dla akcji głównej.
const Color kBackground = Color(0xFF0B0B0D);
const Color kSurface = Color(0xFF1B1B20);
const Color kText = Color(0xFFF2F2F5);
const Color kTextSecondary = Color(0xFF9A9AA6);
const Color kAccent = Color(0xFFFFB86B);
const Color kSuccess = Color(0xFF34D399);
const Color kDanger = Color(0xFFF87171);

ThemeData buildTabletTheme() {
  final base = ThemeData(
    brightness: Brightness.dark,
    useMaterial3: true,
    colorScheme: const ColorScheme.dark(
      primary: kAccent,
      onPrimary: Color(0xFF0B0B0D),
      secondary: kSuccess,
      onSecondary: Color(0xFF0B0B0D),
      surface: kSurface,
      onSurface: kText,
      error: kDanger,
      onError: Color(0xFF0B0B0D),
    ),
    scaffoldBackgroundColor: kBackground,
  );
  return base.copyWith(
    textTheme: base.textTheme.apply(bodyColor: kText, displayColor: kText).copyWith(
          headlineMedium: const TextStyle(fontSize: 30, fontWeight: FontWeight.w700, letterSpacing: -0.5),
          headlineSmall: const TextStyle(fontSize: 24, fontWeight: FontWeight.w600),
          titleMedium: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600),
          bodyLarge: const TextStyle(fontSize: 17, height: 1.4),
          bodyMedium: const TextStyle(fontSize: 15, height: 1.4, color: kTextSecondary),
        ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: kSurface,
      border: OutlineInputBorder(borderRadius: BorderRadius.circular(12), borderSide: BorderSide.none),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(12),
        borderSide: const BorderSide(color: Color(0xFF2A2A33)),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(12),
        borderSide: const BorderSide(color: kAccent, width: 1.6),
      ),
      labelStyle: const TextStyle(color: kTextSecondary),
      contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 18),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        backgroundColor: kAccent,
        foregroundColor: const Color(0xFF0B0B0D),
        minimumSize: const Size(0, 56),
        textStyle: const TextStyle(fontSize: 17, fontWeight: FontWeight.w700),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
        padding: const EdgeInsets.symmetric(horizontal: 24),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        foregroundColor: kText,
        minimumSize: const Size(0, 56),
        side: const BorderSide(color: Color(0xFF2A2A33)),
        textStyle: const TextStyle(fontSize: 16, fontWeight: FontWeight.w600),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
        padding: const EdgeInsets.symmetric(horizontal: 24),
      ),
    ),
    cardTheme: CardThemeData(
      color: kSurface,
      elevation: 0,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      margin: EdgeInsets.zero,
    ),
    snackBarTheme: const SnackBarThemeData(
      backgroundColor: Color(0xFF26262E),
      contentTextStyle: TextStyle(color: kText, fontSize: 16),
      behavior: SnackBarBehavior.floating,
    ),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith((states) => states.contains(WidgetState.selected) ? kAccent : kTextSecondary),
      trackColor: WidgetStateProperty.resolveWith((states) => states.contains(WidgetState.selected) ? kAccent.withValues(alpha: 0.35) : const Color(0xFF2A2A33)),
    ),
  );
}
