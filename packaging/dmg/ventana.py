# La ventana que se abre con el .dmg, para dmgbuild. La usa scripts/package.sh.
#
# El diseño está en Claude Design: «Instalación en Mac». fondo.png y fondo@2x.png salen de fondo.svg
# y dmgbuild los une para las pantallas Retina. Con una imagen de fondo Finder escribe los nombres en
# negro, también en modo oscuro: por eso el fondo es claro.

files = [defines["app"]]  # noqa: F821, lo pone dmgbuild
symlinks = {"Applications": "/Applications"}
format = "UDZO"

background = defines["fondo"]  # noqa: F821
# El alto incluye la barra de título, que mide 28 o 32 puntos según el macOS. Al fondo le sobran unos
# puntos abajo para llenar la ventana en los dos casos.
window_rect = ((200, 200), (660, 452))
default_view = "icon-view"
icon_size = 128
text_size = 12
# El centro de cada icono, a los lados de la flecha del fondo.
icon_locations = {"RepoDeck.app": (180, 210), "Applications": (480, 210)}
