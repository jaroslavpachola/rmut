"""Running the scenarios: one in a temp dir of its own, -j N of them
in processes of their own, the report."""

import importlib
import pkgutil
import traceback

from .paths import *  # noqa: F401,F403
from .terminal import Rmut


def scenarios_all():
    """Every scenario_* function of the modules in scenarios/, by
    module name and then in the order each module defines them. A
    scenario is found, not listed: one written is one run. Two of the
    same name would make the name filter and --one ambiguous, so they
    stop the run."""
    import scenarios
    found = []
    seen = {}
    for info in sorted(pkgutil.iter_modules(scenarios.__path__), key=lambda i: i.name):
        module = importlib.import_module(f"scenarios.{info.name}")
        own = [f for n, f in vars(module).items()
               if n.startswith("scenario_") and callable(f)
               and getattr(f, "__module__", None) == module.__name__]
        own.sort(key=lambda f: f.__code__.co_firstlineno)
        for f in own:
            if f.__name__ in seen:
                raise SystemExit(f"{f.__name__} in both {seen[f.__name__]} and {info.name}")
            seen[f.__name__] = info.name
            found.append(f)
    return found


def run_one(scenario):
    """One scenario in a temp dir of its own: (passed, report line).
    Whatever rmut it started is closed and reaped however it ended."""
    tmp = tempfile.mkdtemp(prefix="rmut-e2e-")
    # An address history there already, empty: a first start would
    # otherwise learn from the Sent folder a scenario configures
    # (R135), talking over what it looks for. The ones about the
    # history make their own, or remove this one.
    history = os.path.join(tmp, "data", "rmut", "addresses")
    os.makedirs(os.path.dirname(history))
    os.close(os.open(history, os.O_CREAT | os.O_WRONLY, 0o600))
    # A stuck scenario fails rather than holding the run, -j 1 too
    # (under -j its process is also given up on from outside).
    def stuck(_signum, _frame):
        raise TimeoutError(f"stuck for {SCENARIO_TIMEOUT}s")
    old = signal.signal(signal.SIGALRM, stuck)
    signal.alarm(SCENARIO_TIMEOUT)
    try:
        scenario(tmp)
        return True, f"PASS {scenario.__name__}"
    except Exception as exc:  # noqa: BLE001 - report and continue
        return False, f"FAIL {scenario.__name__}: {exc}{where(exc)}"
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, old)
        while Rmut.live:
            Rmut.live.pop().close()
        shutil.rmtree(tmp, ignore_errors=True)


def where(exc):
    """The scenario line an exception came from, ' (compose.py:143)':
    a bare assert says nothing of itself, and a flake seen once in CI
    is found by its line or not at all."""
    frames = [f for f in traceback.extract_tb(exc.__traceback__)
              if os.sep + "scenarios" + os.sep in f.filename]
    if not frames:
        return ""
    return f" ({os.path.basename(frames[-1].filename)}:{frames[-1].lineno})"


# A scenario that has not finished in this long is stuck, not slow:
# the longest takes well under a minute on its own.
SCENARIO_TIMEOUT = 300


def run_child(name):
    """A scenario in a process of its own, for -j: nothing it leaves
    behind (Rmut.live, a fake server's thread, a signal handler) can
    reach the next one, and a hang costs its own slot only."""
    try:
        out = subprocess.run(
            [sys.executable, os.path.join(E2E, "run.py"), "--one", name],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            timeout=SCENARIO_TIMEOUT, text=True,
        ).stdout.strip()
    except subprocess.TimeoutExpired:
        return False, f"FAIL {name}: no result after {SCENARIO_TIMEOUT}s"
    lines = out.splitlines()
    last = lines[-1] if lines else ""
    if last.startswith("PASS "):
        return True, last
    if last.startswith("FAIL "):
        return False, out
    return False, f"FAIL {name}: no result line\n{out}"


def main():
    if not os.path.exists(RMUT):
        print(f"missing {RMUT}; run `cargo build` first", file=sys.stderr)
        return 1
    args = sys.argv[1:]
    # --one NAME: the child half of -j, one scenario by its exact name.
    if args[:1] == ["--one"]:
        by_name = {s.__name__: s for s in scenarios_all()}
        passed, line = run_one(by_name[args[1]])
        print(line)
        return 0 if passed else 1
    # -j N / -jN / --jobs N: scenarios at once, each in a process of
    # its own; the CPU count by default, -j 1 runs them in order in
    # this process, as before.
    jobs = os.cpu_count() or 1
    words = []
    it = iter(args)
    for arg in it:
        if arg in ("-j", "--jobs"):
            jobs = int(next(it))
        elif arg.startswith("-j"):
            jobs = int(arg[2:])
        else:
            words.append(arg)
    jobs = max(jobs, 1)
    # run.py [NAME...]: only the scenarios whose name holds one of the
    # words (scenario_urls, or just urls); all of them without any.
    scenarios = [s for s in scenarios_all()
                 if not words or any(w in s.__name__ for w in words)]
    if not scenarios:
        print(f"no scenario matches {' '.join(words)}", file=sys.stderr)
        return 1
    started = time.time()
    failures = []
    if jobs == 1 or len(scenarios) == 1:
        for scenario in scenarios:
            passed, line = run_one(scenario)
            print(line, flush=True)
            if not passed:
                failures.append(line)
    else:
        from concurrent.futures import ThreadPoolExecutor, as_completed
        with ThreadPoolExecutor(max_workers=jobs) as pool:
            running = [pool.submit(run_child, s.__name__) for s in scenarios]
            for done in as_completed(running):
                passed, line = done.result()
                print(line, flush=True)
                if not passed:
                    failures.append(line)
    print(f"{len(scenarios) - len(failures)}/{len(scenarios)} scenarios passed"
          f" in {time.time() - started:.0f}s (-j {jobs})")
    # Finishing order is not the list's: the failures again, together,
    # so they are not lost among the passes.
    if failures and jobs > 1:
        print("failed:")
        for line in failures:
            print(f"  {line.splitlines()[0]}")
    return 1 if failures else 0
