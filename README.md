# EROID VPN — кастомный клиент на ядре Sing-Box 1.14

[Скачать EROID VPN для Windows и Android](https://github.com/puka-21/eroid-vpn/releases/latest)

### Ключевые возможности

* **Все современные протоколы:** VLESS Reality, WireGuard, AmneziaWG, Trojan — стабильная работа на максимальной скорости.
* **Обход ограничений:** маскировка под INCY / HAPP и встроенная подмена HWID для обхода лимита «1 устройство».
* **Умная маршрутизация:** Госуслуги, Сбер, Т-Банк и сайты РФ открываются напрямую, а заблокированные ресурсы (Instagram, YouTube и др.) — через туннель.
* **Встроенный AdBlock:** прямо из коробки блокирует баннерную рекламу и трекеры.
* **Минималистичный дизайн:** 5 тёмных тем (OLED, Cyberpunk, Nordic и др.), одна большая кнопка подключения и ничего лишнего.

### Сборка из исходников

Для больших файлов проекта установите Git LFS и выполните `git lfs pull` после клонирования.

**Windows x64** · В папке `pc` выполните `cargo build --release --locked`. Подробнее в [инструкции Windows](pc/README.md).

**Android** · Откройте папку `android` в Android Studio или запустите Gradle из этой папки с JDK 17 или 21 и Android SDK 35.

```shell
java -classpath gradle/wrapper/gradle-wrapper.jar org.gradle.wrapper.GradleWrapperMain :app:assembleDebug
```

Для сборки только под ARM добавьте `-ParmOnly=true`. APK появится в `app/build/outputs/apk/debug/`.
