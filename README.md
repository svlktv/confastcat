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

Видеоредактор для Windows на базе [Concat](https://github.com/jub0t/Concat). Смотри дубль, обрезай его по курсору и подводи следующий к стыку. Оригиналы остаются на диске; Concat и confastcat можно установить рядом.

<p>
  <a href="https://github.com/svlktv/confastcat/releases/latest/download/confastcat-setup.exe"><img src="assets/readme-tail/download.svg" height="42" alt="Скачать стабильный установщик для Windows x64"></a>
  <a href="https://github.com/svlktv/confastcat/releases"><img src="assets/readme-tail/notes.svg" height="42" alt="Прочитать заметки к релизам"></a>
  <a href="https://github.com/svlktv/confastcat/actions/workflows/confastcat-preview.yml"><img src="assets/readme-tail/preview.svg" height="42" alt="Открыть тестовые Windows-сборки в GitHub Actions"></a>
</p>

Основная кнопка скачивает **стабильный релиз**. На этой странице показана ветка `fix/bulk-mov-heic`; её изменения сначала попадают в тестовую сборку.

## В цифрах

**35 MOV и 35 HEIC:** обычный импорт Concat 0.2.14 планирует 175 фоновых задач, облегчённый импорт confastcat начинает с 70. Это **на 105 задач меньше** при тех же 70 обложках. Для перемотки сравнили две версии самого confastcat: проверяли кадр прокси по оригиналу, а не скорость кодирования.

| Контрольный тест | До правок | После |
| :--- | ---: | ---: |
| Фоновые задачи при импорте 70 файлов | 175 | **70 (−60%)** |
| Готовые обложки, из 70 | 70 | **70** |
| Прокси показывает не тот кадр, из 69 проверок | 25 | **0** |
| После перемотки выбран не тот кадр, из 5 переходов | 2 | **0** |

<details>
<summary><strong>Как измеряли и с чем сравнивали</strong></summary>

**Импорт.** Планирование задач одинаково в [Concat 0.2.14](https://github.com/jub0t/Concat/blob/ef21b1520bb72fd49f6db26191f80784f0ab491f/src/crates/concat/src/studio/bin.rs) и [confastcat 0.2.14.3](https://github.com/svlktv/confastcat/blob/b6c82e0784aaa62d437e423521bcb11c99173f51/src/crates/concat/src/studio/bin.rs). Для сравнения: [облегчённый импорт в ветке](src/crates/concat/src/studio/import_policy.rs). Пустая дорожка, 35 видео со звуком, 35 фотографий, создание прокси включено. Раньше редактор сразу планировал 70 обложек, 35 лент миниатюр, 35 звуковых волн и 35 прокси. В облегчённом режиме сначала нужны только обложки; остальное готовится при просмотре или добавлении клипа на таймлайн. Чтение метаданных выполняется в обоих случаях и в сумму не входит. Это число задач на старте, не замер секунд, FPS или загрузки процессора.

**Кадр в точке монтажа.** На тестовом Linux-стенде с FFmpeg 7.1.6 сравнили [confastcat 0.2.14.3](https://github.com/svlktv/confastcat/commit/b6c82e0) и исправленный прокси из тестовой ревизии `9d85f86`. У [исходного VFR-клипа](https://github.com/jub0t/Concat/blob/ef21b1520bb72fd49f6db26191f80784f0ab491f/src/crates/concat-media/fixtures/vfr-still-screen.mp4) экран темнеет на 2,00 с. Прежний прокси показывал темноту уже на 1,15 с; исправленный меняет кадр на 2,00 с. Все 18 исходных кадров сохранены. Это проверка конкретного образца, не оценка всех VFR-файлов.

</details>

## За монтажным столом

<picture><source media="(prefers-reduced-motion: reduce)" srcset="assets/readme-tail/trim.png"><img src="assets/readme-tail/trim.gif" width="126" alt="Правый хвост клипа обрезается в позиции курсора"></picture>

**Дубль закончился здесь.** Остановись на нужном кадре. `W` отрезает всё справа от курсора, `Q` убирает начало. Заново кликать по видео не нужно, даже если под курсором несколько слоёв. Связанный звук режется вместе с картинкой; одна отмена возвращает оба.

<picture><source media="(prefers-reduced-motion: reduce)" srcset="assets/readme-tail/magnet.png"><img src="assets/readme-tail/magnet.gif" width="126" alt="Два клипа сходятся краями на одной линии"></picture>

**На соседнюю дорожку только по твоей воле.** На главной видеодорожке с включённым магнитом потяни клип к соседнему: края состыкуются без микрозазора. Потяни дальше, за середину соседа, чтобы поменять клипы местами на той же линии. Нужен действительно второй слой? Перетащи клип вверх.

## Когда выбрать Concat, а когда confastcat?

**[Concat](https://github.com/jub0t/Concat)** подойдёт, если работаешь на macOS, Linux или Android либо хочешь оригинальную версию для Windows. Эффекты, субтитры, многодорожечный монтаж, магнит и обрезка `Q`/`W` уже есть в базовом редакторе.

**confastcat** стоит попробовать, если монтируешь на Windows, приносишь со съёмки большие папки MOV/HEIC или часто режешь по курсору. В Windows-сборке этой ветки физические `Q`/`W` срабатывают и как `Й`/`Ц`. Чувствительность магнита на главной дорожке можно настроить: 4, 8, 16 или 24 пикселя.

База сравнения функций: [Concat 0.2.14](https://github.com/jub0t/Concat/tree/v0.2.14). Числа выше относятся к изменениям внутри форка, а не к замеру скорости двух приложений на Windows.

### Установка и исходники

Закрой редактор и запусти `confastcat-setup.exe`. Обновление ставится поверх прежней версии confastcat. Установщик не подписан; контрольная сумма лежит рядом с файлом на [странице релизов](https://github.com/svlktv/confastcat/releases).

[Сборка из исходников](README-upstream.md#build-from-source) · [Горячие клавиши базового редактора](docs/KEYBOARD_SHORTCUTS.md) · [Фрагмент таймлайна в баннере](assets/editor-dark.png)

confastcat — независимый форк. Оригинальный Concat создали **Jareer Abdullah и участники проекта**. [AGPL-3.0-or-later](LICENSE) · [Лицензирование](LICENSING.md) · [Сторонние компоненты](THIRD_PARTY_NOTICES.md).
