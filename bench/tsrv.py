import sys,time
for line in sys.stdin:
    sys.stdout.write('%.6f\n' % time.time()); sys.stdout.flush()
