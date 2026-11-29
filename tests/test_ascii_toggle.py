"""Verify the configured Ctrl+Shift+2 ASCII mode shortcuts in isolated librime."""
import ctypes as c
from pathlib import Path
import re
import sys
import tempfile


class Traits(c.Structure):
    _fields_ = [('size', c.c_int), *[(name, c.c_char_p) for name in
                ('shared', 'user', 'name', 'code', 'version', 'app')],
                ('modules', c.c_void_p), ('level', c.c_int), ('log', c.c_char_p),
                ('prebuilt', c.c_char_p), ('staging', c.c_char_p)]


def main():
    dll_path = Path(sys.argv[1]).resolve()
    custom = Path(__file__).resolve().parents[1] / 'rime-sandbox' / 'rime_ice.custom.yaml'
    text = custom.read_text(encoding='utf-8-sig')
    keys = re.findall(r'accept: "(Control\+Shift\+(?:2|at))", toggle: ascii_mode', text)
    assert keys == ['Control+Shift+2', 'Control+Shift+at'], keys

    lib = c.CDLL(str(dll_path))
    def bind(name, result, *args):
        fn = getattr(lib, 'Rime' + name)
        fn.restype, fn.argtypes = result, args
        return fn

    setup = bind('Setup', None, c.POINTER(Traits))
    deployer = bind('DeployerInitialize', None, c.POINTER(Traits))
    deploy_schema = bind('DeploySchema', c.c_int, c.c_char_p)
    initialize = bind('Initialize', None, c.POINTER(Traits))
    create = bind('CreateSession', c.c_size_t)
    destroy = bind('DestroySession', c.c_int, c.c_size_t)
    select = bind('SelectSchema', c.c_int, c.c_size_t, c.c_char_p)
    process = bind('ProcessKey', c.c_int, c.c_size_t, c.c_int, c.c_int)
    get_option = bind('GetOption', c.c_int, c.c_size_t, c.c_char_p)
    finalize = bind('Finalize', None)

    with tempfile.TemporaryDirectory(prefix='rime-ascii-toggle-') as tmp:
        root = Path(tmp)
        shared, user = root / 'shared', root / 'user'
        shared.mkdir()
        user.mkdir()
        (shared / 'default.yaml').write_text('schema_list:\n  - schema: ascii_toggle\n', encoding='utf-8')
        schema = shared / 'ascii_toggle.schema.yaml'
        bindings = ''.join(f'    - {{ when: always, accept: "{key}", toggle: ascii_mode }}\n' for key in keys)
        schema.write_text('''schema:
  schema_id: ascii_toggle
  name: ASCII toggle test
switches:
  - name: ascii_mode
    states: [中, A]
engine:
  processors: [ascii_composer, key_binder, speller, selector, express_editor]
  segmentors: [abc_segmentor, fallback_segmentor]
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
key_binder:
  bindings:
''' + bindings, encoding='utf-8')
        traits = Traits(c.sizeof(Traits) - c.sizeof(c.c_int), str(shared).encode(),
                        str(user).encode(), b'test', b'test', b'1', b'rime.ascii-toggle',
                        None, 3, b'')
        setup(c.byref(traits))
        deployer(c.byref(traits))
        assert deploy_schema(str(schema).encode()), 'isolated schema deployment failed'
        initialize(c.byref(traits))
        try:
            session = create()
            assert session and select(session, b'ascii_toggle')
            assert get_option(session, b'ascii_mode') == 0
            assert process(session, ord('2'), 1 | 4), 'Ctrl+Shift+2 was not handled'
            assert get_option(session, b'ascii_mode') == 1
            assert process(session, ord('@'), 1 | 4), 'Ctrl+Shift+at was not handled'
            assert get_option(session, b'ascii_mode') == 0
            print('PASS: Ctrl+Shift+2 and Ctrl+Shift+at toggle ASCII mode both ways')
            destroy(session)
        finally:
            finalize()


if __name__ == '__main__':
    main()
