"""Run with the path to a matching-bitness rime.dll."""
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


class Candidate(c.Structure):
    _fields_ = [('text', c.c_char_p), ('comment', c.c_char_p), ('reserved', c.c_void_p)]


class Iterator(c.Structure):
    _fields_ = [('ptr', c.c_void_p), ('index', c.c_int), ('candidate', Candidate)]


def main():
    dll = c.CDLL(str(Path(sys.argv[1]).resolve()))
    source = Path(__file__).resolve().parents[1] / 'rime-sandbox' / 'rime_ice.schema.yaml'
    rules = re.findall(r'^    - (derive/[^\n]+iang\$/[^\n]+?/)(?: *#.*)?$',
                       source.read_text(encoding='utf-8-sig'), re.M)
    assert rules, 'No iang rules read from the suite schema'

    def bind(name, result, *args):
        fn = getattr(dll, 'Rime' + name)
        fn.restype, fn.argtypes = result, args
        return fn

    setup = bind('Setup', None, c.POINTER(Traits))
    init = bind('Initialize', None, c.POINTER(Traits))
    deploy_init = bind('DeployerInitialize', None, c.POINTER(Traits))
    deploy = bind('DeploySchema', c.c_int, c.c_char_p)
    create = bind('CreateSession', c.c_size_t)
    destroy = bind('DestroySession', c.c_int, c.c_size_t)
    select = bind('SelectSchema', c.c_int, c.c_size_t, c.c_char_p)
    key = bind('ProcessKey', c.c_int, c.c_size_t, c.c_int, c.c_int)
    begin = bind('CandidateListBegin', c.c_int, c.c_size_t, c.POINTER(Iterator))
    next_ = bind('CandidateListNext', c.c_int, c.POINTER(Iterator))
    end = bind('CandidateListEnd', None, c.POINTER(Iterator))
    finish = bind('Finalize', None)

    with tempfile.TemporaryDirectory(prefix='rime-iang-') as tmp:
        root = Path(tmp)
        shared, user = root / 'shared', root / 'user'
        shared.mkdir()
        user.mkdir()
        (shared / 'default.yaml').write_text('schema_list:\n  - schema: typo_test\n', encoding='utf-8')
        (shared / 'typo_test.dict.yaml').write_text(
            '---\nname: typo_test\nversion: "1"\n...\n'
            '\u60f3\txiang\t100\n\u4eae\tliang\t100\n\u5f3a\tqiang\t100\n', encoding='utf-8')
        schema = shared / 'typo_test.schema.yaml'
        schema.write_text('''schema:
  schema_id: typo_test
  name: Typo regression
engine:
  processors: [speller, selector, express_editor]
  segmentors: [abc_segmentor, fallback_segmentor]
  translators: [script_translator]
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
  algebra:
''' + ''.join(f'    - "{rule}"\n' for rule in rules) + '''translator:
  dictionary: typo_test
  enable_user_dict: false
''', encoding='utf-8')
        traits = Traits(c.sizeof(Traits) - c.sizeof(c.c_int), str(shared).encode(),
                        str(user).encode(), b'test', b'test', b'1', b'rime.typo_test',
                        None, 3, b'')
        setup(c.byref(traits))
        deploy_init(c.byref(traits))
        assert deploy(str(schema).encode()), 'Schema deployment failed'
        init(c.byref(traits))
        try:
            for spelling, expected in [('xiang', '\u60f3'), ('xaing', '\u60f3'),
                                       ('xinag', '\u60f3'), ('xiagn', '\u60f3'),
                                       ('liagn', '\u4eae'), ('qiagn', '\u5f3a')]:
                session = create()
                assert session
                try:
                    assert select(session, b'typo_test')
                    for ch in spelling:
                        key(session, ord(ch), 0)
                    it = Iterator()
                    assert begin(session, c.byref(it)), f'{spelling}: no candidates'
                    try:
                        assert next_(c.byref(it)) and it.candidate.text.decode() == expected, spelling
                    finally:
                        end(c.byref(it))
                finally:
                    destroy(session)
                print(f'PASS: {spelling}')
        finally:
            finish()


if __name__ == '__main__':
    main()
