# Эмблема МИСИС

В опубликованных макетах стоит текстовая метка «МИСИС» (файл parts/brand.html).

Как поставить официальную эмблему локально:
1. Положите файл эмблемы в project/assets/misis-emblem.svg (или .png и поправьте путь в parts/brand.emblem.html).
2. Замените содержимое parts/brand.html содержимым parts/brand.emblem.html.
3. Пересоберите макеты: `python3 parts/build.py` из папки notebook.

Официальные файлы взяты с misis.ru 18.12.2026 и уже лежат в project/assets/: misis-emblem.svg (цветная), misis-emblem-black.svg, misis-emblem-white.svg. Шаг 1 выполнен, остаются шаги 2 и 3.
