# Локальная проверка

Работайте в изолированном клоне на Windows x64 с Git LFS. Для команд ниже нужны PowerShell 7.3+, MSVC и Windows SDK, Rust MSVC с rustfmt, JDK 21, Android SDK 35 и Build Tools. Версии базовой сборки приведены в [BUILD.md](../BUILD.md). Укажите ANDROID_HOME и JAVA_HOME. Не используйте личный профиль VPN.

## Подготовка

В корне проверяемого коммита выполните в одном сеансе PowerShell

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
git status -sb
git rev-parse HEAD
git lfs pull
./tools/Test-BuildInputs.ps1
./tools/Test-ReleasePolicy.ps1
$fixture = (Resolve-Path tests/fixtures/v1.8.1).Path
$env:EROID_TEST_RELEASE = $fixture
$env:EROID_TEST_SIGNED_DIR = $fixture
```

В фикстуре только открытые метаданные, две отделённые подписи и перечень хешей 1.8.1. Конвертация переводов строк для них выключена. При замене компонентов сверяйте происхождение и суммы с независимым источником до изменения Test-BuildInputs.ps1. [Официальные суммы Gradle](https://gradle.org/release-checksums/) включают wrapper JAR и ZIP. Не отключайте проверку для обхода несовпадения.

## Windows

```powershell
Push-Location pc
try {
    cargo fmt --all -- --check
    cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --locked > $null
    cargo test --locked --no-fail-fast
    cargo build --release --locked
    Get-FileHash target/release/eroid-vpn.exe
} finally { Pop-Location }
```

Модули повторно подключены в lib.rs и main.rs. В отчёте приводите оба запуска, не удваивайте количество уникальных проверок. Тест WFP без повышения прав выходит досрочно. С правами он проверяет транзакцию без активации фильтров. Сетевые тесты запускайте отдельно из pc в тестовой среде

```powershell
cargo test --locked --lib real_local_benchmark -- --ignored --nocapture
cargo test --locked --lib live_rules -- --ignored --nocapture
```

Первый тест использует временный loopback-прокси с прямым выходом к тестовым сервисам. Второй загружает правила MetaCubeX. Они не проверяют внешнего провайдера. Проверьте трей, повторный запуск и завершение на чистой Windows VM. Включение TUN, WFP и смену системного прокси проверяйте на отдельном стенде с возможностью восстановления сети.

## Android

```powershell
Push-Location android
try {
    $gradle = @('-classpath','gradle/wrapper/gradle-wrapper.jar','org.gradle.wrapper.GradleWrapperMain')
    java @gradle :app:dependencies --configuration debugRuntimeClasspath
    java @gradle :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
    Get-FileHash app/build/outputs/apk/debug/app-debug.apk
    foreach ($arm in 'true','false') {
        java @gradle "-ParmOnly=$arm" :app:assembleRelease
        Get-FileHash app/build/outputs/apk/release/app-release-unsigned.apk
    }
} finally { Pop-Location }
```

Оба release-варианта записываются в один путь. Для передачи сохраняйте каждый отдельно до следующей сборки. Debug APK и неподписанные сборки нельзя публиковать как стабильные. Отчёты находятся в `android/app/build/reports` и `android/app/build/test-results`. В полностью подготовленном окружении можно добавить `--offline` в команды Cargo и Gradle.

Для ручного теста используйте отдельный AVD. До начала проверьте его серийный номер и отсутствие пользовательских данных. Укажите номер только своего эмулятора в переменной ANDROID_SERIAL.

```powershell
adb devices
if ($env:ANDROID_SERIAL -notmatch '^emulator-[0-9]+$') { throw 'Select the test AVD' }
adb install -r -t android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -W -n com.eroid.vpn.debug/com.eroid.vpn.MainActivity
adb shell dumpsys activity services com.eroid.vpn.debug
adb shell ip -br addr show
```

1. Сохраните тестовый профиль, перезапустите, сравните состояние. На одноразовом AVD с остановленным приложением проверьте искажённое значение `sealed_v1`. Ожидается предупреждение без возможности записи. Проверьте неизменность повреждённой строки, восстановите тестовую копию и повторите запуск. Отдельно проверьте перенос старого `app_settings`.
2. Запустите локальный тестовый сервер с одноразовыми данными, укажите его в эмуляторе через `adb reverse`. Для доказательства маршрута настройте ответ только на стороне сервера, например на адресе документационного диапазона. Сверьте ответ, отключите тестовый сервер, убедитесь в отсутствии ответа. Включите автопереподключение, восстановите доступ и повторите запрос.
3. После отключения проверьте исчезновение интерфейса и EroidVpnService. Проверьте журнал с фильтром PID. Снимите пробросы тестового стенда. Не публикуйте полный logcat, снимки хранилища и пользовательские данные.

## CI и итог

[Client QA](../.github/workflows/qa.yml) проверяет входы, политику обновлений, зависимости, тесты, форматирование Rust, lint и сборки на Windows. У него только чтение содержимого. Действия [закреплены по SHA](https://docs.github.com/en/actions/reference/security/secure-use). Ключи издателя и публикация в CI отсутствуют. Проверяйте отдельно уязвимости зависимостей, UI, устройства, реальные сети, подписи итоговых сборок и [чек-лист](QA_CHECKLIST.md). Команды для последней проверки комплекта приведены в BUILD.md. Зафиксируйте отрицательные результаты и ограничения рядом с полным SHA вне проверяемого дерева.
