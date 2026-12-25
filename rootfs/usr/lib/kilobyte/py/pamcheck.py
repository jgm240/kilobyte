#!/usr/bin/python3
"""Is this the user's password? For the lock screen, when the account is not one
of this computer's own (/etc/passwd) but a domain's: PAM asks SSSD then.

    pamcheck.py USER        the password on standard input; status 0: yes
"""
import ctypes
import ctypes.util
import sys

PROMPT_ECHO_OFF = 1


class Message(ctypes.Structure):
    _fields_ = [("style", ctypes.c_int), ("text", ctypes.c_char_p)]


class Response(ctypes.Structure):
    _fields_ = [("text", ctypes.c_void_p), ("code", ctypes.c_int)]


CONV = ctypes.CFUNCTYPE(ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.POINTER(Message)),
                        ctypes.POINTER(ctypes.POINTER(Response)), ctypes.c_void_p)


class Conversation(ctypes.Structure):
    _fields_ = [("function", CONV), ("data", ctypes.c_void_p)]


def right(user, password):
    pam = ctypes.CDLL(ctypes.util.find_library("pam") or "libpam.so.0")
    libc = ctypes.CDLL(None)
    libc.calloc.restype = libc.strdup.restype = ctypes.c_void_p
    libc.calloc.argtypes = [ctypes.c_size_t, ctypes.c_size_t]
    libc.strdup.argtypes = [ctypes.c_char_p]

    @CONV
    def answer(n, messages, responses, _):
        # (PAM frees these itself)
        p = libc.calloc(n, ctypes.sizeof(Response))
        responses[0] = ctypes.cast(p, ctypes.POINTER(Response))
        for i in range(n):
            if messages[i].contents.style == PROMPT_ECHO_OFF:
                responses[0][i].text = libc.strdup(password)
        return 0

    h = ctypes.c_void_p()
    pam.pam_start.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.POINTER(Conversation), ctypes.POINTER(ctypes.c_void_p)]
    pam.pam_authenticate.argtypes = pam.pam_end.argtypes = [ctypes.c_void_p, ctypes.c_int]
    conv = Conversation(answer, None)
    if pam.pam_start(b"kilobyte", user, ctypes.byref(conv), ctypes.byref(h)):
        return False
    rc = pam.pam_authenticate(h, 0)
    pam.pam_end(h, rc)
    return rc == 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    typed = sys.stdin.buffer.read().rstrip(b"\0\n")
    sys.exit(0 if typed and right(sys.argv[1].encode(), typed) else 1)
