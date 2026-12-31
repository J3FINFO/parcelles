"""Chargement asynchrone des icônes et miniatures fournies par Windows."""
import queue

from PySide6.QtCore import QObject, QThread, Signal
from PySide6.QtGui import QImage, QPixmap

from core import win32


FORMATS = {"opaque": QImage.Format_RGB32, "straight": QImage.Format_ARGB32,
           "premultiplied": QImage.Format_ARGB32_Premultiplied}


class _Worker(QThread):
    done = Signal(object, QImage)

    def __init__(self, parent):
        super().__init__(parent)
        self.jobs = queue.LifoQueue()

    def run(self):
        win32.com_init()
        while (job := self.jobs.get()) is not None:
            image = QImage()
            try:
                res = win32.shell_image(job[0], job[2])
                if res:
                    raw, w, h, mode = res
                    image = QImage(raw, w, h, w * 4, FORMATS[mode]).copy()
            except OSError:
                pass
            self.done.emit(job, image)


class IconLoader(QObject):
    loaded = Signal(str)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.cache, self.pending = {}, set()
        self.worker = _Worker(self)
        self.worker.done.connect(self._store)
        self.worker.start()

    def get(self, path: str, mtime: float, size: int):
        """Pixmap prête, ou None pendant le chargement."""
        key = (path, mtime, size)
        if key not in self.cache and key not in self.pending:
            self.pending.add(key)
            self.worker.jobs.put(key)
        return self.cache.get(key)

    def _store(self, key, image):
        self.pending.discard(key)
        if len(self.cache) > 3000:
            self.cache.clear()
        self.cache[key] = QPixmap.fromImage(image)
        self.loaded.emit(key[0])

    def stop(self):
        self.worker.jobs.put(None)
        self.worker.wait(2000)
