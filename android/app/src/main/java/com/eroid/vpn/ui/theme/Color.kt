package com.eroid.vpn.ui.theme

import androidx.compose.ui.graphics.Color
import com.eroid.vpn.model.AppTheme

data class ThemeColors(
    val background: Color,
    val surface: Color,
    val surfaceElevated: Color,
    val primary: Color,
    val primaryText: Color,
    val secondaryText: Color,
    val textMuted: Color,
    val border: Color,
    val glass:Boolean=false,
    val pingGood: Color = Color(0xFF3EDB7E),
    val pingMedium: Color = Color(0xFFFFA440),
    val pingBad: Color = Color(0xFFFF727D)
)

fun getThemeColors(theme: AppTheme): ThemeColors {
    return when (theme) {
        AppTheme.GLASS -> ThemeColors(
            background=Color(0xFF080F21),surface=Color(0x82203250),surfaceElevated=Color(0xD4283B5D),
            primary=Color(0xFF81F1E6),primaryText=Color(0xFFF4FAFF),secondaryText=Color(0xFFD4DFF7),
            textMuted=Color(0xFFA8BBD9),border=Color(0x4DC2DEFF),glass=true,pingGood=Color(0xFF81F1E6)
        )
        AppTheme.NORDIC -> ThemeColors(
            background = Color(0xFF0B0E13),
            surface = Color(0xFF15191F),
            surfaceElevated = Color(0xFF1B2129),
            primary = Color(0xFFB2FF66),
            primaryText = Color(0xFFF7F8FC),
            secondaryText = Color(0xFFBCC4CE),
            textMuted = Color(0xFF9CA6B3),
            border = Color(0xFF2B3039),
            pingGood = Color(0xFFB2FF66)
        )
        AppTheme.OLED -> ThemeColors(
            background = Color(0xFF000000),
            surface = Color(0xFF0A0A0A),
            surfaceElevated = Color(0xFF141414),
            primary = Color(0xFFFFFFFF),
            primaryText = Color(0xFFFFFFFF),
            secondaryText = Color(0xFFB0B0B0),
            textMuted = Color(0xFF707070),
            border = Color(0xFF222222)
        )
        AppTheme.CYBERPUNK -> ThemeColors(
            background = Color(0xFF05050A),
            surface = Color(0xFF120F1F),
            surfaceElevated = Color(0xFF1E1736),
            primary = Color(0xFFFF007F),
            primaryText = Color(0xFFFDE8F3),
            secondaryText = Color(0xFFE0B4CE),
            textMuted = Color(0xFF966E87),
            border = Color(0xFF3D234A)
        )
        AppTheme.EMERALD -> ThemeColors(
            background = Color(0xFF06120E),
            surface = Color(0xFF0C241C),
            surfaceElevated = Color(0xFF15382D),
            primary = Color(0xFF00E676),
            primaryText = Color(0xFFE8FDF3),
            secondaryText = Color(0xFFB4E0CC),
            textMuted = Color(0xFF6E9682),
            border = Color(0xFF1C4D3B)
        )
        AppTheme.TOKYO -> ThemeColors(
            background = Color(0xFF10101A),
            surface = Color(0xFF1A1B2E),
            surfaceElevated = Color(0xFF242742),
            primary = Color(0xFF7AA2F7),
            primaryText = Color(0xFFC0CAF5),
            secondaryText = Color(0xFFA9B1D6),
            textMuted = Color(0xFF565F89),
            border = Color(0xFF323759)
        )
    }
}
