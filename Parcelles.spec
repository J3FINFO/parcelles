# Compilation : python -m PyInstaller --clean --noconfirm Parcelles.spec
a = Analysis(['main.py'], pathex=['.'], datas=[], hiddenimports=[], optimize=1,
             excludes=['tkinter', 'unittest', 'pytest', 'PIL', 'numpy', 'win32com', 'pythoncom',
                       'PySide6.QtNetwork', 'PySide6.QtQml', 'PySide6.QtQuick', 'PySide6.QtPdf',
                       'PySide6.QtSvg', 'PySide6.QtOpenGL'])
UNUSED = ('opengl32sw', 'qt6pdf', 'qt6quick', 'qt6qml', 'qt6network', 'qt6opengl', 'qt6svg',
          'qt6virtualkeyboard', 'translations')
a.binaries = [b for b in a.binaries if not any(u in b[0].lower() for u in UNUSED)]
a.datas = [d for d in a.datas if 'translations' not in d[0].lower()]
pyz = PYZ(a.pure)
exe = EXE(pyz, a.scripts, a.binaries, a.datas, [], name='Parcelles', console=False, upx=False,
          icon='parcelles.ico')
