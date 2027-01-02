import atexit
import itertools
import os
import pathlib
import signal
import subprocess
import sys
import time
import threading

CHAIN = "PRANISH_TEST_GROUP_CHAIN"
REGISTRY = pathlib.Path("/tmp/pranish-test-groups")
SEQ = itertools.count()
LOCK = threading.Lock()
OPEN = {}


def test_env(env=None):
    e = dict(os.environ if env is None else env)
    e["PRANISH_NO_BROWSER"] = "1"
    e["CI"] = "1"
    return e


def kill_group(pid):
    if os.name != "posix":
        return
    try:
        if pid > 1 and pid != os.getpgrp():
            os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def group_alive(pid):
    try:
        os.killpg(pid, 0)
        return True
    except (ProcessLookupError, PermissionError):
        return False


def start(args, kw):
    kw = dict(kw)
    e = test_env(kw.get("env"))
    ancestors = [x for x in e.get(CHAIN, "").split(",") if x]
    with LOCK:
        token = str(os.getpid()) + "_" + str(next(SEQ)) + "_" + str(threading.get_ident())
    e[CHAIN] = ",".join(ancestors + [token])
    kw["env"] = e
    if os.name == "posix":
        kw["start_new_session"] = True
    p = subprocess.Popen(args, **kw)
    if ancestors:
        REGISTRY.mkdir(parents=True, exist_ok=True)
        for a in ancestors:
            with open(REGISTRY / a, "a") as f:
                f.write(str(p.pid) + "\n")
    return p, token


def finish(p, token):
    groups = []
    reg = REGISTRY / token
    try:
        groups = [int(x) for x in reg.read_text().split()]
    except FileNotFoundError:
        pass
    if os.name == "posix":
        alive = [g for g in reversed(groups) if group_alive(g)]
        if group_alive(p.pid):
            alive.insert(0, p.pid)
        if alive:
            for g in alive:
                try:
                    if g > 1 and g != os.getpgrp():
                        os.killpg(g, signal.SIGTERM)
                except (ProcessLookupError, PermissionError):
                    pass
            try:
                p.wait(timeout=1)
            except subprocess.TimeoutExpired:
                pass
            for g in alive:
                if group_alive(g):
                    kill_group(g)
    elif p.poll() is None:
        p.kill()
    p.wait()
    try:
        reg.unlink()
    except FileNotFoundError:
        pass


def run(args, input=None, capture_output=False, timeout=None, check=False, **kw):
    if input is not None:
        if kw.get("stdin") is not None:
            raise ValueError("stdin and input arguments may not both be used")
        kw["stdin"] = subprocess.PIPE
    if capture_output:
        if kw.get("stdout") is not None or kw.get("stderr") is not None:
            raise ValueError("stdout and stderr arguments may not be used with capture_output")
        kw["stdout"] = subprocess.PIPE
        kw["stderr"] = subprocess.PIPE
    p, token = start(args, kw)
    finished = False
    try:
        try:
            deadline = None if timeout is None else time.monotonic() + timeout
            pending_input = input
            interval = 0.05
            while True:
                wait = interval
                if deadline is not None:
                    wait = min(wait, max(0.0, deadline - time.monotonic()))
                try:
                    stdout, stderr = p.communicate(pending_input, timeout=wait)
                    break
                except subprocess.TimeoutExpired:
                    pending_input = None
                    if deadline is not None and time.monotonic() >= deadline:
                        raise
                    if p.poll() is not None:
                        finish(p, token)
                        finished = True
                        stdout, stderr = p.communicate(timeout=2)
                        break
                    interval = min(interval * 2, 1.0)
        except BaseException:
            if not finished:
                finish(p, token)
                finished = True
            try:
                p.communicate(timeout=1)
            except Exception:
                pass
            raise
        if not finished:
            finish(p, token)
            finished = True
    finally:
        for stream in (p.stdin, p.stdout, p.stderr):
            if stream is not None:
                try:
                    stream.close()
                except Exception:
                    pass
    result = subprocess.CompletedProcess(p.args, p.returncode, stdout, stderr)
    if check:
        result.check_returncode()
    return result


def check_call(args, **kw):
    return run(args, check=True, **kw).returncode


def check_output(args, **kw):
    kw["stdout"] = subprocess.PIPE
    return run(args, check=True, **kw).stdout


def popen(args, **kw):
    p, token = start(args, kw)
    with LOCK:
        OPEN[p.pid] = (p, token)
    return p


def cleanup(p):
    with LOCK:
        item = OPEN.pop(p.pid, None)
    if item is not None:
        finish(item[0], item[1])


@atexit.register
def cleanup_all():
    with LOCK:
        items = list(OPEN.values())
        OPEN.clear()
    for p, token in items:
        try:
            finish(p, token)
        except Exception:
            pass
