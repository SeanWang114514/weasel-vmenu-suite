"""Verify Ctrl+Shift+1/5 mode shortcuts in an isolated librime deployment."""
import ctypes as c
from pathlib import Path
import re
import shutil
import sys
import tempfile
import time


class Traits(c.Structure):
    _fields_ = [('size', c.c_int), *[(name, c.c_char_p) for name in
                ('shared', 'user', 'name', 'code', 'version', 'app')],
                ('modules', c.c_void_p), ('level', c.c_int), ('log', c.c_char_p),
                ('prebuilt', c.c_char_p), ('staging', c.c_char_p)]


def main():
    dll_path = Path(sys.argv[1]).resolve()
    repo = Path(__file__).resolve().parents[1]
    source = repo / 'rime-sandbox'
    custom = (source / 'default.custom.yaml').read_text(encoding='utf-8-sig')
    lines = custom.splitlines()
    for key, action in [('Control+Shift+1', 'select: .next'),
                        ('Control+Shift+exclam', 'select: .next'),
                        ('Control+Shift+5', 'toggle: full_shape'),
                        ('Control+Shift+percent', 'toggle: full_shape')]:
        assert any('accept: "%s"' % key in line and action in line for line in lines), (key, action)

    lib = c.CDLL(str(dll_path))
    def bind(name, result, *args):
        fn = getattr(lib, 'Rime' + name)
        fn.restype, fn.argtypes = result, args
        return fn

    setup = bind('Setup', None, c.POINTER(Traits))
    deployer = bind('DeployerInitialize', None, c.POINTER(Traits))
    deploy_config = bind('DeployConfigFile', c.c_int, c.c_char_p, c.c_char_p)
    deploy_schema = bind('DeploySchema', c.c_int, c.c_char_p)
    initialize = bind('Initialize', None, c.POINTER(Traits))
    finalize = bind('Finalize', None)
    create = bind('CreateSession', c.c_size_t)
    destroy = bind('DestroySession', c.c_int, c.c_size_t)
    select_schema = bind('SelectSchema', c.c_int, c.c_size_t, c.c_char_p)
    current = bind('GetCurrentSchema', c.c_int, c.c_size_t, c.c_char_p, c.c_size_t)
    process = bind('ProcessKey', c.c_int, c.c_size_t, c.c_int, c.c_int)
    get_option = bind('GetOption', c.c_int, c.c_size_t, c.c_char_p)

    with tempfile.TemporaryDirectory(prefix='rime-modekeys-', ignore_cleanup_errors=True) as tmp:
        user = Path(tmp)
        for path in source.glob('*.yaml'):
            if path.name not in ('user.yaml', 'installation.yaml'):
                shutil.copy2(path, user / path.name)
        for name in ('cn_dicts', 'en_dicts', 'opencc', 'lua'):
            if (source / name).is_dir():
                shutil.copytree(source / name, user / name)
        bigram = source / 'predict-bigram.txt'
        if bigram.exists():
            shutil.copy2(bigram, user / 'predict-bigram.txt')
        traits = Traits(c.sizeof(Traits) - c.sizeof(c.c_int), str(dll_path.parent / 'data').encode(),
                        str(user).encode(), b'test', b'test', b'1', b'rime.modekeys', None, 3, b'')
        setup(c.byref(traits))
        deployer(c.byref(traits))
        assert deploy_config(b'default.yaml', b'config_version'), 'default config deployment failed'
        assert deploy_schema(str(user / 'rime_ice.schema.yaml').encode()), 'rime_ice deployment failed'
        assert deploy_schema(str(user / 'melt_eng.schema.yaml').encode()), 'melt_eng deployment failed'
        initialize(c.byref(traits))
        try:
            session = create()
            assert session and select_schema(session, b'rime_ice')
            release = 1 << 30
            def press(code, mask):
                handled = process(session, code, mask)
                process(session, code, mask | release)
                time.sleep(0.15)
                return handled

            schema_buffer = c.create_string_buffer(256)

            def schema():
                assert current(session, schema_buffer, c.sizeof(schema_buffer)), 'RimeGetCurrentSchema failed'
                return schema_buffer.value.decode()

            assert schema() == 'rime_ice', schema()
            assert press(ord('1'), 5), 'Ctrl+Shift+1 was not handled'
            assert schema() == 'melt_eng', 'Ctrl+Shift+1 did not switch schema: ' + schema()
            assert press(ord('1'), 5), 'Ctrl+Shift+1 in melt_eng was not handled'
            assert schema() == 'rime_ice', 'Ctrl+Shift+1 did not switch back: ' + schema()
            assert press(ord('!'), 5), 'Ctrl+Shift+exclam was not handled'
            assert schema() == 'melt_eng', 'Ctrl+Shift+exclam did not switch schema: ' + schema()
            assert press(ord('!'), 5), 'Ctrl+Shift+exclam in melt_eng was not handled'
            assert schema() == 'rime_ice', 'Ctrl+Shift+exclam did not switch back: ' + schema()
            wide = lambda: bool(get_option(session, b'full_shape'))
            before = wide()
            assert press(ord('5'), 5), 'Ctrl+Shift+5 was not handled'
            assert wide() != before, 'Ctrl+Shift+5 did not toggle full width'
            assert press(ord('%'), 5), 'Ctrl+Shift+percent was not handled'
            assert wide() == before, 'Ctrl+Shift+percent did not toggle back'
            ascii_mode = lambda: bool(get_option(session, b'ascii_mode'))
            before = ascii_mode()
            assert press(ord('2'), 5), 'Ctrl+Shift+2 was not handled'
            assert ascii_mode() != before, 'Ctrl+Shift+2 did not toggle ascii mode'
            assert press(ord('@'), 5), 'Ctrl+Shift+at was not handled'
            assert ascii_mode() == before, 'Ctrl+Shift+at did not toggle back'
            print('PASS: Ctrl+Shift+1/5 round-trip both schemas; Ctrl+Shift+2 toggles ascii mode', flush=True)
            destroy(session)
        finally:
            finalize()


if __name__ == '__main__':
    main()
