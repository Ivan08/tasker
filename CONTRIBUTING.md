# Участие в проекте · Contributing · Cómo colaborar

[Русский](README.md) · [English](README.en.md) · [Español](README.es.md)

## Сообщить о проблеме

Откройте [обращение](https://github.com/Ivan08/tasker/issues/new/choose). Приложите вывод `tasker --version`, версию ядра, тип сеанса и короткие шаги для повторения. Для графиков укажите интервал и время, когда возник разрыв. Для GPU укажите модель и версию драйвера.

Скрывайте имена пользователей, пути, IP, командные строки и личные данные на скриншотах. `--snapshot` содержит сведения о процессах. Для уязвимостей используйте [закрытый канал](SECURITY.md).

Перед изменением прочитайте [отчёт и методику](docs/quality.md). Запустите `make check` и добавьте тест, который воспроизводит исправленную ошибку. Для изменений интерфейса проверьте узкое окно и обычный размер, X11 и Wayland. Для оптимизаций приложите сопоставимые замеры до и после. Сохраните возможность запускать приложение одним файлом.

### Локальная проверка перед отправкой

В новом клоне один раз выполните `make hooks`. Работайте в `main`, проверяйте изменения командой `make check` и отправляйте коммиты напрямую через `git push`. Локальный хук `pre-push` проверяет снимок, который получит `main`. Незакоммиченные правки на результат не влияют. Если у вас настроен собственный хук, подключите к нему `scripts/pre-push`, передав входные данные Git.

Codefactor запускается только локально. Исправляйте все ошибки и предупреждения, включая архитектурные замечания и ошибки разбора, без подавлений, исключений и повышения порогов. `make check` включает `make codefactor`. Для первого запуска на Linux x86-64 нужны `curl`, `sha256sum` и `jq`. Скрипт загружает [Codefactor 0.1.5](https://github.com/codefactor-app/core/releases/tag/v0.1.5) в `target/codefactor` и сверяет SHA-256. Повторная проверка работает без сети. Отчёт сохраняется в `target/reports/codefactor.json`.

## Report an issue

[Open an issue](https://github.com/Ivan08/tasker/issues/new/choose) with `tasker --version`, the kernel version, session type and short reproduction steps. For chart gaps include the sampling interval and timing. For GPU problems include the model and driver version.

Redact usernames, paths, IPs, command lines and personal details in screenshots. `--snapshot` includes process information. Report vulnerabilities [privately](SECURITY.md).

Review the [test methods](docs/quality.en.md), run `make check` and add a regression test for bug fixes. Check narrow and regular windows on X11 and Wayland for UI changes. Include comparable before and after measurements for optimizations. Keep the one-file runtime.

### Local check before pushing

Run `make hooks` once per clone. Work on `main`, run `make check` and send commits directly with `git push`. The local `pre-push` hook checks the exact tree that will reach `main`. Uncommitted edits do not affect the results. If you have a custom hook, call `scripts/pre-push` from it and pass Git's standard input through.

Codefactor runs only on your machine. Fix all errors and warnings, including architectural findings and parse errors, without suppressions, exclusions or raising thresholds. `make check` includes `make codefactor`. The first run on Linux x86-64 uses `curl`, `sha256sum` and `jq`. The script downloads [Codefactor 0.1.5](https://github.com/codefactor-app/core/releases/tag/v0.1.5) to `target/codefactor` and verifies SHA-256. Subsequent scans run offline. Find the report at `target/reports/codefactor.json`.

## Informar de un problema

[Abre una incidencia](https://github.com/Ivan08/tasker/issues/new/choose) con la salida de `tasker --version`, la versión del núcleo, el tipo de sesión y los pasos para reproducir el problema. Si hay huecos en las gráficas, indica el intervalo de muestreo y cuándo aparecen. Para errores de GPU, incluye el modelo y la versión del controlador.

Oculta usuarios, rutas, direcciones IP, líneas de comandos y datos personales en las capturas. `--snapshot` incluye información sobre procesos. Comunica las vulnerabilidades [en privado](SECURITY.md).

Consulta la [metodología de pruebas](docs/quality.es.md), ejecuta `make check` y añade una prueba de regresión cuando corrijas un error. Comprueba los cambios de interfaz en ventanas estrechas y normales con X11 y Wayland. Acompaña las optimizaciones de mediciones comparables antes y después. Conserva la ejecución desde un único archivo.

### Comprobación local antes del envío

Ejecuta `make hooks` una vez por clon. Trabaja en `main`, ejecuta `make check` y envía los cambios directamente con `git push`. El gancho local `pre-push` comprueba el contenido exacto que recibirá `main`. Los cambios sin confirmar no influyen en el resultado. Si ya usas un gancho personalizado, llama a `scripts/pre-push` desde él y pásale la entrada estándar de Git.

Codefactor se ejecuta solo en tu equipo. Corrige todos los errores y advertencias, incluidos los problemas de arquitectura y los errores de análisis, sin suprimir avisos, excluir archivos ni elevar los umbrales. `make check` incluye `make codefactor`. La primera ejecución en Linux x86-64 utiliza `curl`, `sha256sum` y `jq`. El script descarga [Codefactor 0.1.5](https://github.com/codefactor-app/core/releases/tag/v0.1.5) en `target/codefactor` y verifica la suma SHA-256. Las siguientes ejecuciones funcionan sin conexión. El informe está en `target/reports/codefactor.json`.
