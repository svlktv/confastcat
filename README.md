<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="assets/readme-tail/promo.png">
  <img src="assets/readme-tail/promo.gif" width="1120" alt="confastcat. Смотри дубль. Отсекай хвост. Знак кота в форме C сменяется фрагментом монтажной дорожки">
</picture>

# confastcat

<p>
  <a href="https://github.com/svlktv/confastcat/tree/fix/bulk-mov-heic"><img src="assets/readme-tail/badge-preview.svg" height="22" alt="Ветка разработки: 0.2.15"></a>
  <a href="https://github.com/svlktv/confastcat/releases"><img src="assets/readme-tail/badge-os.svg" height="22" alt="Windows x64"></a>
  <a href="LICENSE"><img src="assets/readme-tail/badge-license.svg" height="22" alt="Лицензия: AGPL-3.0 или новее"></a>
</p>

Видеоредактор для Windows x64 с аппаратным декодированием H.264 и HEVC на базе [Concat](https://github.com/jub0t/Concat). Смотри дубль, обрезай его по курсору и подводи следующий к стыку. Оригиналы остаются на диске; Concat и confastcat можно установить рядом.

<p>
  <a href="https://github.com/svlktv/confastcat/releases/latest/download/confastcat-setup.exe"><img src="assets/readme-tail/download.svg" height="42" alt="Скачать стабильный установщик для Windows x64"></a>
  <a href="https://github.com/svlktv/confastcat/releases"><img src="assets/readme-tail/notes.svg" height="42" alt="Прочитать заметки к релизам"></a>
  <a href="https://github.com/svlktv/confastcat/actions/workflows/confastcat-preview.yml"><img src="assets/readme-tail/preview.svg" height="42" alt="Открыть тестовые Windows-сборки в GitHub Actions"></a>
</p>

Основная кнопка скачивает **стабильный релиз**. Новые изменения проходят [тестовую сборку Windows](https://github.com/svlktv/confastcat/actions/workflows/confastcat-preview.yml) перед попаданием в основную ветку. [Исходники стабильной сборки](https://github.com/svlktv/confastcat/tree/confastcat) остаются доступны отдельно.

## В цифрах

**35 MOV и 35 HEIC:** на старте confastcat ставит в очередь **на 105 задач меньше**. А на тестовом видео с переменной частотой кадров его прокси показывает смену сцены на той же отметке, что и оригинал.

| Контрольный тест | Concat 0.2.14 | confastcat 0.2.15 (dev) |
| :--- | ---: | ---: |
| Фоновые задачи при импорте 70 файлов | 175 | **70 (−60%)** |
| Обложки в очереди, из 70 файлов | 70 | **70** |
| Не та сцена при просмотре прокси, из 69 проверок | 25 | **0** |
| Не та сцена после перемотки, из 5 переходов | 2 | **0** |
| Смена сцены в прокси (в оригинале **2,00 с**) | 1,15 с | **2,00 с** |

Строки про импорт считают задачи; остальные проверяют точность кадра. Это не замер скорости Windows-приложения.

<details>
<summary><strong>Как повторить сравнение</strong></summary>

**Импорт.** На пустой дорожке с включёнными прокси Concat сразу планирует 70 обложек, 35 лент миниатюр, 35 звуковых волн и 35 прокси. В облегчённом режиме confastcat начинает с обложек. Как только понадобится первое видео, число задач вырастет до 73. Если использовать все 35 видео, будут запланированы те же 175 задач. Чтение метаданных выполняется в обоих случаях и в сумму не входит.

**Просмотр прокси.** Один [тестовый клип](https://github.com/jub0t/Concat/blob/ef21b1520bb72fd49f6db26191f80784f0ab491f/src/crates/concat-media/fixtures/vfr-still-screen.mp4), Rust 1.95.0 и FFmpeg 7.1.6 под Linux. Прокси созданы и прочитаны движком каждой версии. Сравнивали белую и чёрную сцены с оригиналом, в том числе при пяти переходах с пустым кэшем. Обе версии сохранили все 18 исходных кадров и длительность 2,30 с; различалось время, в которое появлялся нужный кадр.

[Исходники тестов, версии и ожидаемые результаты](docs/benchmarks/)

</details>

## За монтажным столом

<picture><source media="(prefers-reduced-motion: reduce)" srcset="assets/readme-tail/trim.png"><img src="assets/readme-tail/trim.gif" width="126" alt="Правый хвост клипа обрезается в позиции курсора"></picture>

**Дубль закончился здесь.** Остановись на нужном кадре. `W` отрезает всё справа от курсора, `Q` убирает начало. Заново кликать по видео не нужно, даже если под курсором несколько слоёв. Связанный звук режется вместе с картинкой; одна отмена возвращает оба.

<picture><source media="(prefers-reduced-motion: reduce)" srcset="assets/readme-tail/magnet.png"><img src="assets/readme-tail/magnet.gif" width="126" alt="Два клипа сходятся краями на одной линии"></picture>

**На соседнюю дорожку только по твоей воле.** На главной видеодорожке с включённым магнитом потяни клип к соседнему: края состыкуются без микрозазора. Потяни дальше, за середину соседа, чтобы поменять клипы местами на той же линии. Нужен действительно второй слой? Перетащи клип вверх.

## Когда выбрать Concat, а когда confastcat?

**[Concat](https://github.com/jub0t/Concat)** подойдёт, если работаешь на macOS, Linux или Android либо хочешь оригинальную версию для Windows. Эффекты, субтитры, многодорожечный монтаж, магнит и обрезка `Q`/`W` уже есть в базовом редакторе.

**confastcat** стоит попробовать, если монтируешь на Windows, приносишь со съёмки большие папки MOV/HEIC или часто режешь по курсору. В Windows-сборке этой ветки физические `Q`/`W` срабатывают и как `Й`/`Ц`. Чувствительность магнита на главной дорожке можно настроить: 4, 8, 16 или 24 пикселя.

Основа форка и база сравнения: [Concat 0.2.14](https://github.com/jub0t/Concat/tree/v0.2.14).

### Установка и исходники

Закрой редактор и запусти `confastcat-setup.exe`. Обновление ставится поверх прежней версии confastcat. Установщик не подписан; контрольная сумма лежит рядом с файлом на [странице релизов](https://github.com/svlktv/confastcat/releases).

[Сборка из исходников](README-upstream.md#build-from-source) · [Горячие клавиши базового редактора](docs/KEYBOARD_SHORTCUTS.md) · [Фрагмент таймлайна в баннере](assets/editor-dark.png)

confastcat — независимый форк. Оригинальный Concat создали **Jareer Abdullah и участники проекта**. [AGPL-3.0-or-later](LICENSE) · [Лицензирование](LICENSING.md) · [Сторонние компоненты](THIRD_PARTY_NOTICES.md).
