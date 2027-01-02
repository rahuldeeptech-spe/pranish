import ctypes
import sys
from pathlib import Path

name = {"darwin": "libmathlib.dylib", "win32": "mathlib.dll"}.get(sys.platform, "libmathlib.so")
lib = ctypes.CDLL(str(Path(__file__).parent / name))
lib.mathlib_add.argtypes = [ctypes.c_int64, ctypes.c_int64]
lib.mathlib_add.restype = ctypes.c_int64
lib.mathlib_greet.argtypes = [ctypes.c_char_p]
lib.mathlib_greet.restype = ctypes.c_void_p
lib.mathlib_third.argtypes = [ctypes.c_int64]
lib.mathlib_third.restype = ctypes.c_int64
lib.mathlib_error.restype = ctypes.c_char_p
lib.mathlib_free.argtypes = [ctypes.c_void_p]

print(lib.mathlib_add(2, 3))
text = lib.mathlib_greet("Asha".encode())
print(ctypes.string_at(text).decode())
lib.mathlib_free(text)
print(lib.mathlib_third(1), lib.mathlib_error())
lib.mathlib_third(9)
print(lib.mathlib_error().decode().splitlines()[0])
