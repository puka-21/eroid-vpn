# Проверка и сборка EROID VPN 1.8.1

## Проверка загрузки

[Релиз 1.8.1](https://github.com/puka-21/eroid-vpn/releases/tag/v1.8.1) содержит EXE, два APK, `SHA256SUMS.txt`, сведения о сборке `BUILD-INFO.json` и отделённую подпись CMS `BUILD-INFO.p7s`. В JSON записаны коммит, версии инструментов, параметры сборки и SHA-256 файлов. Дополнительный файл `BUILD-INFO.sig` содержит подпись SHA256withRSA тем же ключом для встроенного обновления Android. Windows использует CMS из `BUILD-INFO.p7s`. Обе подписи охватывают исходные байты JSON. Не пересохраняйте его перед проверкой.

Скачайте нужный файл и обе части подписанных сведений в одну папку. Возьмите [скрипт проверки из тега v1.8.1](https://github.com/puka-21/eroid-vpn/blob/v1.8.1/tools/Verify-Release.ps1). Проверьте, что в нём указан ожидаемый отпечаток сертификата. Из корня исходников выполните в PowerShell 7 или новее

```powershell
./tools/Verify-Release.ps1 -Directory ./downloads -Artifact EROID-VPN-1.8.1.exe
```

Замените имя на имя нужного APK или скачайте все семь файлов релиза и опустите параметр `-Artifact`. Скрипт сверяет сертификат по отпечатку, проверяет подпись сведений о сборке и сравнивает SHA-256 скачанных файлов. Он не добавляет сертификаты в хранилище доверенных. При несовпадении не запускайте файл.

Для независимой проверки идентичности издателя получите отпечаток по доверенному каналу. Если все данные, включая скрипт, получены из одного репозитория, его компрометация может затронуть и саму проверку.

Для проверки логики встроенного обновления укажите папку с подписанными файлами в `EROID_TEST_RELEASE` для Cargo и в `EROID_TEST_SIGNED_DIR` для Gradle. Для явного сетевого теста Windows из папки `pc` выполните `cargo test --locked --lib real_local_benchmark -- --ignored --nocapture`. Он использует временный локальный прокси с прямым выходом, без изменения системного прокси или TUN.

### Отпечатки сертификатов SHA-256

| Файлы | SHA-256 сертификата |
| --- | --- |
| Windows Authenticode и подпись сведений о сборке | `42E232642B036DBDBB13CAEEF207E882441F7C3FB9C843AE409834DB9F3405A1` |
| Оба APK | `559E06588AD30B008453989076AE6FB2E2667F0890A71934C1B1F87D1915E8D0` |

**Windows**. Сертификат самоподписанный, без доверенной метки времени. Windows может показать неизвестного издателя и ошибку доверия к цепочке. Не добавляйте его в корневые центры сертификации. Для просмотра отпечатка в PowerShell 7 на Windows выполните

```powershell
(Get-AuthenticodeSignature ./downloads/EROID-VPN-1.8.1.exe).SignerCertificate.GetCertHashString('SHA256')
```

**Android**. Оба релизных пакета используют отдельный ключ, схемы подписи v2 и v3. Команда из Android SDK Build Tools проверяет подписи и показывает отпечаток

```shell
apksigner verify --verbose --print-certs downloads/EROID-VPN-1.8.1-arm.apk
```

Для простой проверки целостности можно сравнить `Get-FileHash -Algorithm SHA256` или `sha256sum -c SHA256SUMS.txt` с опубликованными значениями. Сама по себе контрольная сумма не удостоверяет автора файла.

## Исходники

Клонируйте репозиторий с установленным Git LFS. Из корня клона выполните

```shell
git checkout v1.8.1
git lfs pull
git rev-parse HEAD
```

Сверьте коммит с `BUILD-INFO.json`. Файлы `pc/bin/*.gz` и `android/app/libs/libbox.aar` поставляются готовыми. Их SHA-256 указаны в поле `inputs`. Список зависимостей и их роль описаны в [SECURITY.md](SECURITY.md). Подписи и параметры среды могут изменить байты файла при повторной сборке. Побайтовая воспроизводимость не проверялась.

### Windows x64

Использовались Rust и Cargo 1.99.1, цель `x86_64-pc-windows-msvc`, MSVC Build Tools и Windows SDK. В каталоге `pc` выполните

```powershell
cargo test --locked
cargo build --release --locked
Copy-Item ./target/release/eroid-vpn.exe ./EROID-VPN-1.8.1.exe
```

Для подписи своей сборки используйте собственный сертификат подписи кода с закрытым ключом в хранилище текущего пользователя. Передайте SHA-1 идентификатор сертификата в переменной `EROID_CERT_ID`. Параметр `/sha1` выбирает сертификат, хеш файла задаётся через `/fd SHA256`.

```powershell
signtool sign /fd SHA256 /sha1 "$env:EROID_CERT_ID" /s My /d "EROID VPN 1.8.1" EROID-VPN-1.8.1.exe
```

[Документация SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool)

### Android

Использовались JDK 21, Gradle 8.9, Android Gradle Plugin 8.7.2, Kotlin 2.0.21, Android SDK 35 и Build Tools 36.0.0 для проверки и подписи. Минимальная версия Android 7.0 (API 24). Пакет релиза `com.eroid.vpn.release`, версия 1.8.1, код версии 10. Тестовая сборка имеет суффикс `.debug`.

Укажите SDK в переменной `ANDROID_HOME` или в локальном `local.properties`. В каталоге `android` выполните

```powershell
$wrapper = 'gradle/wrapper/gradle-wrapper.jar'
$gradle = 'org.gradle.wrapper.GradleWrapperMain'
java -classpath $wrapper $gradle :app:testDebugUnitTest :app:lintDebug
java -classpath $wrapper $gradle "-ParmOnly=true" :app:assembleRelease
Copy-Item app/build/outputs/apk/release/app-release-unsigned.apk arm-unsigned.apk
java -classpath $wrapper $gradle "-ParmOnly=false" :app:assembleRelease
Copy-Item app/build/outputs/apk/release/app-release-unsigned.apk universal-unsigned.apk
```

ARM включает armeabi-v7a и arm64-v8a. Универсальная сборка дополнительно включает x86 и x86_64. Оба варианта формируются по одному пути, поэтому сохраните первый перед сборкой второго.

Подпишите каждый файл собственным релизным ключом за пределами репозитория. Укажите путь в `EROID_KEYSTORE` и псевдоним ключа в `EROID_ALIAS`. Введите пароль по запросу инструмента.

```powershell
apksigner sign --ks "$env:EROID_KEYSTORE" --ks-key-alias "$env:EROID_ALIAS" --out EROID-VPN-1.8.1-arm.apk arm-unsigned.apk
apksigner sign --ks "$env:EROID_KEYSTORE" --ks-key-alias "$env:EROID_ALIAS" --out EROID-VPN-1.8.1.apk universal-unsigned.apk
foreach ($apk in 'EROID-VPN-1.8.1-arm.apk','EROID-VPN-1.8.1.apk') {
    zipalign -c -P 16 4 $apk
    apksigner verify --verbose --print-certs $apk
}
```

Сохраните защищённую резервную копию ключа для следующих обновлений. APK со своей подписью нельзя установить поверх сборки с другой подписью этого же пакета. Подробнее в [документации Android о подписи](https://developer.android.com/studio/publish/app-signing).


## Перевод интерфейса

Клиенты используют общий каталог [locales/en.json](locales/en.json). При сборке нужна папка `locales` в корне репозитория рядом с `pc` и `android`. Rust включает файл в EXE, а Gradle упаковывает его в assets обоих APK. Русские строки служат ключами. Сохраняйте номера подстановок, спецификаторы формата и служебные символы. Тесты сверяют набор подстановок в двух языках.
