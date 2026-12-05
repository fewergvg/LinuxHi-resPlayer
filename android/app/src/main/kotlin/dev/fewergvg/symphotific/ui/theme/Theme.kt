package dev.fewergvg.symphotific.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import dev.fewergvg.symphotific.model.ThemeMode

private val SymphotificDarkScheme = darkColorScheme(
    primary = Color(0xFF8C97FF),
    onPrimary = Color(0xFF10132A),
    primaryContainer = Color(0xFF282E58),
    onPrimaryContainer = Color(0xFFE0E4FF),
    secondary = Color(0xFF5FE3B8),
    background = Color(0xFF0E1017),
    surface = Color(0xFF151822),
    surfaceVariant = Color(0xFF1E2230),
    onBackground = Color(0xFFEEF1FA),
    onSurface = Color(0xFFEEF1FA),
    onSurfaceVariant = Color(0xFFA0A7BD),
    outline = Color(0xFF2B3042),
)

private val SymphotificAmoledScheme = SymphotificDarkScheme.copy(
    background = Color(0xFF000000),
    surface = Color(0xFF0A0B0F),
    surfaceVariant = Color(0xFF14161E),
)

private val SymphotificLightScheme = lightColorScheme(
    primary = Color(0xFF4B56D2),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFE0E3FF),
    onPrimaryContainer = Color(0xFF151C5A),
    secondary = Color(0xFF0D9488),
    background = Color(0xFFF6F7FC),
    surface = Color(0xFFFFFFFF),
    surfaceVariant = Color(0xFFECEEF6),
    onBackground = Color(0xFF131622),
    onSurface = Color(0xFF131622),
    onSurfaceVariant = Color(0xFF5A6177),
    outline = Color(0xFFDCE0EE),
)

@Composable
fun SymphotificAppTheme(
    mode: ThemeMode = ThemeMode.DARK,
    content: @Composable () -> Unit,
) {
    val scheme = when (mode) {
        ThemeMode.DARK -> SymphotificDarkScheme
        ThemeMode.AMOLED -> SymphotificAmoledScheme
        ThemeMode.LIGHT -> SymphotificLightScheme
    }
    MaterialTheme(
        colorScheme = scheme,
        typography = Typography,
        content = content,
    )
}
