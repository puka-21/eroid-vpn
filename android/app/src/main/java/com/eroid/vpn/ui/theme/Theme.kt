package com.eroid.vpn.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import com.eroid.vpn.model.AppTheme

val LocalThemeColors = staticCompositionLocalOf { getThemeColors(AppTheme.NORDIC) }

@Composable
fun EroidVpnTheme(
    appTheme: AppTheme = AppTheme.NORDIC,
    accent: Long = 0,
    content: @Composable () -> Unit
) {
    val themeColors = getThemeColors(appTheme).let { if (accent == 0L) it else it.copy(primary = androidx.compose.ui.graphics.Color(accent)) }
    val colorScheme = darkColorScheme(
        primary = themeColors.primary,
        background = themeColors.background,
        surface = themeColors.surface,
        onPrimary = themeColors.background,
        onBackground = themeColors.primaryText,
        onSurface = themeColors.primaryText
    )

    CompositionLocalProvider(LocalThemeColors provides themeColors, LocalContentColor provides themeColors.primaryText) {
        MaterialTheme(
            colorScheme = colorScheme,
            content = content
        )
    }
}
