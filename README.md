# Моя музыка

Неофициальный клиент Яндекс Музыки для Windows и Android. Синхронизирует избранное, сохраняет доступные песни в MP3 и воспроизводит их без сети.

**[Скачать установщик для Windows](https://github.com/Holorigg/ya-music-downloader/releases/download/v2.1.0/MyMusic-Setup.exe)** · [Скачать APK для Android](https://github.com/Holorigg/ya-music-downloader/releases/download/v2.0.4/Ya-Music-Downloader-2.0.4-Android.apk)

| Платформа | Версия | Как запустить |
| --- | --- | --- |
| Windows 10 22H2 / 11, x64 | [2.1.0](https://github.com/Holorigg/ya-music-downloader/releases/tag/v2.1.0) | Запусти `MyMusic-Setup.exe`. Права администратора не нужны. |
| Windows без установки | [2.1.0](https://github.com/Holorigg/ya-music-downloader/releases/download/v2.1.0/MyMusic.exe) | Сохрани `MyMusic.exe` в удобной папке и открой его. |
| Android 8 и новее | [2.0.4](https://github.com/Holorigg/ya-music-downloader/releases/tag/v2.0.4) | Установи APK поверх предыдущей версии. |

## Первый запуск

1. Открой «Аккаунт» и войди через официальный сайт Яндекса.
2. В настройках выбери папку для сохранения музыки.
3. Открой библиотеку и запусти синхронизацию.

При переходе с Windows 2.0.4 сначала закрой старую версию. Установщик сохраняет профиль и музыку. В дальнейшем проверять новые версии можно в настройках.

[Инструкция](docs/usage.md) · [Все релизы](https://github.com/Holorigg/ya-music-downloader/releases) · [Сообщить о проблеме](https://github.com/Holorigg/ya-music-downloader/issues)

## Windows

![Главная Windows в тёмной теме](docs/screenshots/desktop-rust-dark.png)

**Ctrl+K** открывает поиск по Яндекс Музыке, **Ctrl+F** ищет в библиотеке. В каталоге есть чарты России и мира, плейлисты, персональная подборка и похожие треки. Сердечко меняет избранное в аккаунте. Скачанные песни играют внутри приложения, остальные открываются на сайте Яндекс Музыки.

[Каталог](docs/screenshots/desktop-rust-catalog.png) · [Синхронный текст](docs/screenshots/desktop-rust-stage.png) · [Светлая тема](docs/screenshots/desktop-rust-light.png)

## Android

<p align="center">
  <img src="docs/screenshots/android-dark.png" width="280" alt="Android: тёмная тема">
  <img src="docs/screenshots/android-light.png" width="280" alt="Android: светлая тема">
</p>

## Возможности

- Синхронизация избранного без повторной загрузки сохранённых песен.
- Восстановление библиотеки из существующих экспортов после переустановки
  или запуска с пустой базой: проверяются имя с ID, теги и полный MP3.
- Выбор папки, проверка файлов, продолжение после остановки и повтор ошибок.
- ID3-теги и обложки.
- **Тексты песен — WIP:** Яндекс отдаёт их нестабильно, они могут вообще не
  подтянуться. Если текст удалось получить, он сохраняется в MP3 и `.txt`,
  синхронный — также в `.lrc`.
- Поиск по библиотеке и плейлист `.m3u8`.
- Архив снятых лайков: записи можно скрыть или очистить, файлы сохраняются.
- Тёмная, светлая и системная темы. Необязательная автосинхронизация.
- Вход через официальный сайт Яндекса и повторный вход из приложения.

| | Windows | Android |
|---|---|---|
| Интерфейс | Rust / GPUI CE | Java / Material 3 |
| Воспроизведение | Встроенный плеер | Встроенный плеер |
| Автосинхронизация | Пока приложение открыто, включая свёрнутое окно | Фоновая задача Android |
| Системные цвета | Тема Windows и цвета обложки | Material You на поддерживаемых устройствах |

Автоматический режим изначально выключен. На Android время фонового запуска
зависит от ограничений системы; есть настройка «Только Wi-Fi».

## Запуск из исходников

### Windows

Нужны Rust x64 MSVC, Visual Studio Build Tools с C++ и Windows SDK.

```powershell
cd desktop
.\build-rust.ps1
.\Start-Music.cmd
```

[Установка, CLI и расположение данных](desktop/README.md).

### Android

**Android 8.0 и новее.** Один универсальный APK для ARM64, 32-битного ARM,
x86 и x86_64. Привязки к производителю процессора нет: Snapdragon, MediaTek,
Exynos, Kirin, Tensor и Unisoc подходят при совместимой версии Android.

Приложение написано на Java и не содержит нативных библиотек `.so`;
отдельный APK под каждый чип не требуется. Это следует из состава сборки
и [правил совместимости Android](https://developer.android.com/google/play/requirements/64-bit).
Основные сценарии проверены на Honor 200; другие устройства пока не тестировались.

Google Play Services не нужны. Для загрузки нужен интернет, для воспроизведения
сохранённых песен — нет. Папка выбирается через системное окно; рекомендуется
`Music/Моя музыка`. Динамические цвета доступны на Android 12+ при поддержке
прошивки. Фоновую синхронизацию можно включить отдельно.

Для сборки нужны JDK 17, Android SDK Platform 35 и Build Tools 35.0.0.

```powershell
cd android
.\gradlew.bat :app:assembleDebug
```

[Совместимость, сборка APK и подпись](android/README.md).
Debug-версия устанавливается отдельно от обычной «Моей музыки».

После запуска войди на вкладке «Аккаунт», выбери папку и нажми синхронизацию.
[Подробное руководство](docs/usage.md) · [Разработка и проверки](docs/contributing.md).

Сохраняются полные MP3, которые сервис предоставляет вошедшему аккаунту;
для подписочного контента нужен активный Плюс. Доступность конкретного трека,
обложки и текста зависит от сервиса.

## Лицензия и благодарности

Собственный код — [MIT](LICENSE). Зависимости и сторонние материалы сохраняют
свои лицензии: [полный перечень](docs/third-party-notices.md).

Спасибо [MarshalX / yandex-music-api](https://github.com/MarshalX/yandex-music-api)
за описание форматов и параметров API, [Qt for Python](https://doc.qt.io/qtforpython-6/),
[Material Components](https://github.com/material-components/material-components-android),
[Mutagen](https://github.com/quodlibet/mutagen) и [FFmpeg](https://ffmpeg.org/)
за компоненты приложения. В прежнем клиенте Windows Python-библиотека `yandex-music-api` не импортируется.

Иконка приложения создана с GPT Image. Близкий проект сообщества:
[llistochek/yandex-music-downloader](https://github.com/llistochek/yandex-music-downloader).
