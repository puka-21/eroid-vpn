package com.eroid.vpn.core

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import android.content.Context
import android.content.SharedPreferences
import com.eroid.vpn.model.AppSettings
import com.eroid.vpn.model.SubscriptionProfile
import com.google.gson.Gson

class PreferencesManager(context: Context) {

    private val prefs: SharedPreferences = context.getSharedPreferences("eroid_vpn_prefs", Context.MODE_PRIVATE)
    private val gson = Gson()

    companion object {
        private const val KEY_SETTINGS = "app_settings"
    }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val alias = "eroid.local.settings.v1"
        (store.getKey(alias, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance("AES", "AndroidKeyStore")
        generator.init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256).build())
        return generator.generateKey()
    }

    fun saveSettings(settings: AppSettings): Boolean = runCatching {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        check(cipher.iv.size == 12)
        val sealed = cipher.iv + cipher.doFinal(gson.toJson(settings).toByteArray())
        prefs.edit().putString("sealed_v1", Base64.encodeToString(sealed, Base64.NO_WRAP))
            .remove(KEY_SETTINGS).apply()
        true
    }.getOrDefault(false)

    fun loadSettings(): AppSettings {
        return try {
            val sealed = prefs.getString("sealed_v1", null)
            val json = if (sealed != null) {
                val bytes = Base64.decode(sealed, Base64.NO_WRAP)
                val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, 12))
                String(cipher.doFinal(bytes, 12, bytes.size - 12), Charsets.UTF_8)
            } else prefs.getString(KEY_SETTINGS, null) ?: return AppSettings()
            val settings = gson.fromJson(json, AppSettings::class.java) ?: AppSettings()
            if (settings.core.stack.equals("mixed", ignoreCase = true) || settings.core.stack.isBlank()) {
                settings.core.stack = "gvisor"
            }
            val profiles = if (settings.subscriptions.isEmpty() &&
                (settings.subscriptionUrl.isNotBlank() || settings.nodes.isNotEmpty())) {
                listOf(SubscriptionProfile(settings.subscriptionUrl.trim(), settings.nodes))
            } else settings.subscriptions
            val count = profiles.sumOf { it.servers.size }
            settings.copy(subscriptions = profiles, subscriptionUrl = "", nodes = mutableListOf(),
                selectedNodeIndex = settings.selectedNodeIndex.takeIf { it in 0 until count } ?: 0).also { if (sealed == null) saveSettings(it) }
        } catch (_: Exception) {
            AppSettings()
        }
    }
}
