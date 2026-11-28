#!/usr/bin/env python3
"""Regression: trivia before ! must not hide a cache's external inputs.

LUST_BIN selects the compiler. Every rebuild is compared with rustc, after
changing only the included file or environment (the source stays unchanged).
"""
import os
from pathlib import Path
import subprocess
import tempfile


def run(args, env):
    return subprocess.run(args, env=env, check=True, capture_output=True, timeout=30).stdout


def main():
    root = Path(__file__).resolve().parents[1]
    suffix = '.exe' if os.name == 'nt' else ''
    lust = Path(os.environ.get('LUST_BIN', root / 'target' / 'release' / ('lust' + suffix))).resolve()
    env = dict(os.environ, LUST_NO_DAEMON='1')
    env.pop('LUST_NO_CACHE', None)
    with tempfile.TemporaryDirectory(prefix='lust-outside-inputs-') as directory:
        base = Path(directory)
        for name in ['include_str', 'include_bytes', 'env', 'option_env']:
            for index, gap in enumerate([' ', '\n', '/* gap */', '// gap\n']):
                case = base / f'{name}-{index}'
                case.mkdir()
                env['LUST_CACHE_DIR'] = str(case / 'cache')
                argument = 'CRAB_CACHE_INPUT_TEST' if 'env' in name else 'input.txt'
                expr = f'{name}{gap}!("{argument}")'
                if name == 'option_env':
                    expr += '.unwrap()'
                if name == 'include_bytes':
                    expr += '[0]'
                source = case / 'main.rs'
                source.write_text(f'fn main() {{ println!("{{}}", {expr}); }}')
                cached, oracle = case / ('cached' + suffix), case / ('oracle' + suffix)
                for value in ['first', 'second']:
                    (case / 'input.txt').write_text(value)
                    env['CRAB_CACHE_INPUT_TEST'] = value
                    run([str(lust), 'build', str(source), '-o', str(cached)], env)
                    run(['rustc', '--edition=2024', str(source), '-o', str(oracle)], env)
                    actual, expected = run([str(cached)], env), run([str(oracle)], env)
                    assert actual == expected, (name, gap, value, actual, expected)
    print('ok: 32 cached builds match rustc after external-input changes')


if __name__ == '__main__':
    main()
