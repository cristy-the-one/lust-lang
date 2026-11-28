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
        # 5 macros x 5 gaps x 2 external values. `include!` pastes tokens, so
        # the file is a string literal. Gaps are written as bytes: on Windows
        # text mode would turn the CRLF gap into CR CR LF.
        names = ['include_str', 'include_bytes', 'include', 'env', 'option_env']
        gaps = [' ', '\n', '\r\n', '/* gap */', '// gap\n']
        forms = [(str(index), gap, '', '') for index, gap in enumerate(gaps)]
        # A shebang is discarded by Rust's lexer. Quotes there must not hide
        # a real macro in the body by looking like a multi-line raw string.
        forms.append(('shebang', '', '#!/r#"\n', ' // "# //\n'))
        forms.append(('bom-shebang', '', '\ufeff#!/r#"\n', ' // "# //\n'))
        for name in names:
            for label, gap, prefix, suffix_text in forms:
                case = base / f'{name}-{label}'
                case.mkdir()
                env['LUST_CACHE_DIR'] = str(case / 'cache')
                argument = 'CRAB_CACHE_INPUT_TEST' if 'env' in name else 'input.txt'
                expr = f'{name}{gap}!("{argument}")'
                if name == 'option_env':
                    expr += '.unwrap()'
                if name == 'include_bytes':
                    expr += '[0]'
                source = case / 'main.rs'
                source.write_bytes(f'{prefix}fn main() {{ println!("{{}}", {expr});{suffix_text} }}\n'.encode())
                cached, oracle = case / ('cached' + suffix), case / ('oracle' + suffix)
                for value in ['first', 'second']:
                    payload = f'"{value}"' if name == 'include' else value
                    (case / 'input.txt').write_bytes(payload.encode())
                    env['CRAB_CACHE_INPUT_TEST'] = value
                    run([str(lust), 'build', str(source), '-o', str(cached)], env)
                    run(['rustc', '--edition=2024', str(source), '-o', str(oracle)], env)
                    actual, expected = run([str(cached)], env), run([str(oracle)], env)
                    assert actual == expected, (name, label, gap, value, actual, expected)
    print(f'ok: {len(names) * len(forms) * 2} cached builds match rustc after external-input changes')


if __name__ == '__main__':
    main()
