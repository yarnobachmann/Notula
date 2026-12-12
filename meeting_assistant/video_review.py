"""On-demand local video frame and face locations for speaker review."""
import sys


def preview(path, seconds):
    try:
        import cv2
    except ImportError as exc:
        raise RuntimeError("Installeer opencv-python in dezelfde Python-omgeving als Notula.") from exc

    capture = cv2.VideoCapture(path)
    try:
        if not capture.isOpened():
            raise ValueError("Dit videobestand kan niet worden geopend.")
        capture.set(cv2.CAP_PROP_POS_MSEC, seconds * 1000)
        ok, frame = capture.read()
        if not ok:
            raise ValueError("Geen beeld beschikbaar op dit tijdstip.")
    finally:
        capture.release()

    height, width = frame.shape[:2]
    if width > 900:
        frame = cv2.resize(frame, (900, max(1, round(height * 900 / width))))
    gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
    detector = cv2.CascadeClassifier(cv2.data.haarcascades + "haarcascade_frontalface_default.xml")
    faces = detector.detectMultiScale(gray, scaleFactor=1.1, minNeighbors=5, minSize=(28, 28))
    for x, y, w, h in faces:
        cv2.rectangle(frame, (x, y), (x + w, y + h), (167, 224, 116), 2)
    ok, image = cv2.imencode(".jpg", frame)
    if not ok:
        raise ValueError("Het videobeeld kon niet worden weergegeven.")
    return image.tobytes()


if __name__ == "__main__":
    try:
        if sys.platform == "win32":
            import msvcrt
            import os
            msvcrt.setmode(sys.stdout.fileno(), os.O_BINARY)
        sys.stdout.buffer.write(preview(sys.argv[1], float(sys.argv[2])))
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        raise SystemExit(1)
