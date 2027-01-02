import shutil
import subprocess
import sys
import urllib.request

from common import ROOT, WORK, run

exe = WORK / "guests"
built = run("build", ROOT / "compiler/tests/serve/guests.pn", "--release", "-o", exe)
if built.returncode:
    sys.exit(built.stderr)
server = subprocess.Popen([exe], stdout=subprocess.PIPE, text=True)
port = int(server.stdout.readline())
web = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def ask(path):
    return web.open(f"http://127.0.0.1:{port}{path}", timeout=5).read()


def memory():
    return int(subprocess.run(["ps", "-o", "rss=", "-p", str(server.pid)], capture_output=True, text=True).stdout)


def work(count):
    for i in range(count):
        if ask(f"/find?q=hello{i}&x={'y' * 2000}") != f"hello{i}".encode():
            sys.exit("wrong answer")


work(300)
before = memory()
work(4000)
after = memory()
ask("/stop")
server.wait()
exe = WORK / "tasks"
built = run("build", ROOT / "compiler/tests/serve/tasks.pn", "--release", "-o", exe)
if built.returncode:
    sys.exit(built.stderr)
server = subprocess.Popen([exe], stdout=subprocess.PIPE, text=True)
server.stdout.readline()
few = memory()
server.stdout.readline()
many = memory()
server.wait()
shutil.rmtree(WORK)
print(f"steady: server memory {before} KB, then {after} KB after 4000 requests")
print(f"steady: task memory {few} KB, then {many} KB after 2000 more tasks")
sys.exit(after > before + 300 or many > few + 2000)
