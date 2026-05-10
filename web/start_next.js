const { spawn } = require('child_process');
const fs = require('fs');

const out = fs.openSync('dev_stdout.log', 'a');
const err = fs.openSync('dev_stderr.log', 'a');

const nextPath = require('path').join(__dirname, 'node_modules', '.bin', 'next.cmd');
const child = spawn(nextPath, ['dev'], {
  cwd: __dirname,
  detached: true,
  stdio: ['ignore', out, err]
});

child.unref();
console.log('Started Next.js with PID:', child.pid);
