package com.eroid.vpn.ui
import com.eroid.vpn.tr

import android.app.Activity
import android.content.Context
import android.graphics.BitmapFactory
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.eroid.vpn.addQuickControl
import com.eroid.vpn.core.SettingsTransfer
import com.eroid.vpn.core.subscriptionLink
import com.eroid.vpn.model.AppSettings
import com.eroid.vpn.ui.theme.LocalThemeColors
import com.google.zxing.*
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import kotlinx.coroutines.*
import java.io.ByteArrayOutputStream

private fun Context.message(text: String) = Toast.makeText(this, text, Toast.LENGTH_LONG).show()

private fun readQr(context: Context, uri: Uri): String {
    val options = BitmapFactory.Options().apply {
        inJustDecodeBounds = true
        inSampleSize = 1
    }
    fun decode() = context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
    decode()
    require(options.outWidth > 0 && options.outHeight > 0)
    while (maxOf(options.outWidth, options.outHeight) / options.inSampleSize > 2048) options.inSampleSize *= 2
    options.inJustDecodeBounds = false
    val bmp = requireNotNull(decode())
    val pixels = IntArray(bmp.width * bmp.height)
    bmp.getPixels(pixels, 0, bmp.width, 0, 0, bmp.width, bmp.height)
    val source = RGBLuminanceSource(bmp.width, bmp.height, pixels)
    bmp.recycle()
    val hints = mapOf(DecodeHintType.TRY_HARDER to true, DecodeHintType.CHARACTER_SET to "UTF-8")
    fun read(src: LuminanceSource) = QRCodeReader().decode(BinaryBitmap(HybridBinarizer(src)), hints).text
    return runCatching { read(source) }.getOrElse { read(source.invert()) }
}

@Composable
fun QrActions(scan: Boolean, scanned: () -> Unit, onRead: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var reading by remember { mutableStateOf(false) }
    fun accept(text: String) {
        val content = text.trim()
        if (subscriptionLink(content)) {
            onRead(content)
            context.message(tr("Ссылка распознана. Проверьте её и нажмите «Добавить»."))
        } else context.message(tr("В QR-коде нет поддерживаемой ссылки"))
    }
    val camera = rememberLauncherForActivityResult(ScanContract()) { result ->
        if (result.contents != null) accept(result.contents)
    }
    val image = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri != null) scope.launch {
            reading = true
            try {
                accept(withContext(Dispatchers.IO) { readQr(context, uri) })
            } catch (e: CancellationException) { throw e }
            catch (_: Exception) { context.message(tr("QR-код не найден. Попробуйте другое изображение.")) }
            finally { reading = false }
        }
    }
    fun launchScanner() {
            runCatching {
                camera.launch(ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                    .setOrientationLocked(false).setBeepEnabled(false).setBarcodeImageEnabled(false)
                    .setPrompt(tr("Наведите камеру на QR-код подписки")))
            }.onFailure { context.message(tr("Камера недоступна. Выберите изображение.")) }
    }
    LaunchedEffect(scan) { if (scan) { scanned(); launchScanner() } }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Action(tr("Сканировать QR"), !reading) { launchScanner() }
        Action(if (reading) tr("Чтение…") else tr("Из фото"), !reading) { image.launch("image/*") }
    }
}

private fun readBackup(context: Context, uri: Uri): SettingsTransfer {
    val bytes = ByteArrayOutputStream()
    requireNotNull(context.contentResolver.openInputStream(uri)).use { input ->
        val chunk = ByteArray(8192)
        while (true) {
            val count = input.read(chunk)
            if (count <= 0) break
            require(bytes.size() + count <= SettingsTransfer.LIMIT)
            bytes.write(chunk, 0, count)
        }
    }
    return SettingsTransfer.parse(bytes.toString("UTF-8"))
}

@Composable
fun Convenience(settings: AppSettings, busy: Boolean, apply: (SettingsTransfer) -> Unit) {
    val context = LocalContext.current
    val colors = LocalThemeColors.current
    val scope = rememberCoroutineScope()
    var links by rememberSaveable { mutableStateOf(false) }
    var draft by remember { mutableStateOf<SettingsTransfer?>(null) }
    var processing by remember { mutableStateOf(false) }
    val export = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null) scope.launch {
            processing = true
            try {
                val include = links
                links = false
                withContext(Dispatchers.IO) {
                    val data = SettingsTransfer.export(settings, include)
                    requireNotNull(context.contentResolver.openOutputStream(uri, "wt")).use { it.write(data.toByteArray()) }
                }
                context.message(tr("Настройки сохранены"))
            } catch (e: CancellationException) { throw e }
            catch (_: Exception) { context.message(tr("Не удалось сохранить файл настроек")) }
            finally { processing = false }
        }
    }
    val import = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            processing = true
            try { draft = withContext(Dispatchers.IO) { readBackup(context, uri) } }
            catch (e: CancellationException) { throw e }
            catch (_: Exception) { context.message(tr("Нужен файл настроек EROID до 1 МБ")) }
            finally { processing = false }
        }
    }
    Panel {
        Text(tr("Быстрый доступ"), fontWeight = FontWeight.Bold)
        Text(tr("Подключение к выбранному серверу одним нажатием."), fontSize = 14.sp, color = colors.secondaryText)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Action(tr("В шторку")) { (context as? Activity)?.addQuickControl(true) }
            Action(tr("Виджет")) { (context as? Activity)?.addQuickControl(false) }
        }
    }
    Panel {
        Text(tr("Перенос настроек"), fontWeight = FontWeight.Bold)
        Text(tr("Темы, DNS и правила для Windows и Android. Приложения и системные параметры остаются в пределах одной платформы."),
            fontSize = 14.sp, color = colors.secondaryText)
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(tr("Включить ссылки подписок"), Modifier.weight(1f), fontSize = 14.sp)
            Switch(links, { links = it }, enabled = !processing)
        }
        if (links) Text(tr("Ссылки с ключами попадут в файл без шифрования. Храните его в надёжном месте."),
            color = colors.pingMedium, fontSize = 13.sp)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Action(tr("Экспорт"), !processing && !busy) { export.launch("eroid-settings.json") }
            Action(tr("Импорт"), !processing && !busy) { import.launch(arrayOf("*/*")) }
        }
    }
    draft?.let { data ->
        AlertDialog(onDismissRequest = { draft = null }, title = { Text(tr("Импортировать настройки?")) },
            text = { Text(tr("Файл заменит тему, DNS и правила. Сайтов — {0}, ссылок — {1}. ", data.sites.size, data.links.size) +
                tr("Существующие подписки останутся. Новые ссылки загрузятся после подтверждения. ") +
                tr("Используйте только доверенные файлы. Переподключите VPN для применения.")) },
            confirmButton = { TextButton({ draft = null; apply(data) }, enabled = !busy) { Text(tr("Применить")) } },
            dismissButton = { TextButton({ draft = null }) { Text(tr("Отмена")) } })
    }
}
