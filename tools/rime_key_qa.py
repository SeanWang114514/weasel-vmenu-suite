#!/usr/bin/env python3
# -*- coding: utf-8 -*-
r"""librime 按键路径回归：裸数字 / 回车 / v→f 纯数字常用语。

为什么需要它：Weasel 的 TSF 客户端把「输入法是否消费这个键」当作是否放行的判据，
而 Lua 处理器、punctuator、express_editor 的行为只有真实 librime 才能确定。
本脚本直接加载 rime.dll（走 rime_get_api 的 RimeApi 函数表），喂真实按键，
断言三件事：

  1. 输入框为空时按数字 → handled=False，输入框仍为空，且不产生 commit
     （三个数字打出去就是三个数字，浏览器/Excel/聊天框都该收到它们）。
  2. 输入框为空时按 Return / KP_Enter → handled=False（应用自己拿到回车）。
  3. v → f → 完整数字编码 → 一次 Enter → 上屏该条常用语；
     没有这条编码则不上屏并把输入清空。

用法（Windows，Python 3.10+）：

  python tools/rime_key_qa.py \
      --rime-dll "D:\软件\小狼毫输入法改版\weasel-0.17.4\rime.dll" \
      --shared-dir "D:\软件\小狼毫输入法改版\weasel-0.17.4\data" \
      --profile "%%APPDATA%%/Rime"

  --profile 会被复制到 --work（默认 %%TEMP%% 下的 rime_key_qa_user）里跑，原 profile 只读不写；
  复制时跳过 build/、*.userdb、backup-*，并用 --prebuilt 指向已编译好的 build 目录，
  因此不需要重新部署。测试用的常用语条目只写进这份副本，
  favorites 是 Lua 直接读 YAML，不需要重编译词典。

已知限制：字母编码常用语的「候选第 2 位 + 回车」由 menu_filter 在编译后的
favorites 词典上重排，本 harness 不重编译词典，所以这条路径不在这里断言。
"""
import argparse
import ctypes
import os
import shutil
import sys
import time
from ctypes import (POINTER, Structure, byref, c_char_p, c_int, c_size_t,
                    c_void_p, CFUNCTYPE)

# ---------------------------------------------------------------- librime 结构

class RimeTraits(Structure):
    _fields_ = [('data_size', c_int),
                ('shared_data_dir', c_char_p), ('user_data_dir', c_char_p),
                ('distribution_name', c_char_p), ('distribution_code_name', c_char_p),
                ('distribution_version', c_char_p), ('app_name', c_char_p),
                ('modules', POINTER(c_char_p)), ('min_log_level', c_int),
                ('log_dir', c_char_p), ('prebuilt_data_dir', c_char_p),
                ('staging_dir', c_char_p)]


class RimeComposition(Structure):
    _fields_ = [('length', c_int), ('cursor_pos', c_int), ('sel_start', c_int),
                ('sel_end', c_int), ('preedit', c_char_p)]


class RimeCandidate(Structure):
    _fields_ = [('text', c_char_p), ('comment', c_char_p), ('reserved', c_void_p)]


class RimeMenu(Structure):
    _fields_ = [('page_size', c_int), ('page_no', c_int), ('is_last_page', c_int),
                ('highlighted_candidate_index', c_int), ('num_candidates', c_int),
                ('candidates', POINTER(RimeCandidate)), ('select_keys', c_char_p)]


class RimeCommit(Structure):
    _fields_ = [('data_size', c_int), ('text', c_char_p)]


class RimeContext(Structure):
    _fields_ = [('data_size', c_int), ('composition', RimeComposition),
                ('menu', RimeMenu), ('commit_text_preview', c_char_p),
                ('select_labels', POINTER(c_char_p))]


class RimeApi(Structure):
    # rime_api.h 里 data_size 之后是一串函数指针，顺序固定；只按下标取用。
    _fields_ = [('data_size', c_int)] + [('f%d' % i, c_void_p) for i in range(140)]


def slot(api, idx, restype, *argtypes):
    return CFUNCTYPE(restype, *argtypes)(getattr(api, 'f%d' % idx))


# X11 keysym（librime 的 process_key 收的是 keysym，不是 Windows VK）
ESC, RET, KP_ENTER, MINUS = 0xFF1B, 0xFF0D, 0xFF8D, 0x2D
KEY_GAP = 0.06  # 秒；防误触滤镜按真实打字间隔判定，合成按键必须留间隔


def copy_profile(src, dst):
    if os.path.isdir(dst):
        shutil.rmtree(dst, ignore_errors=True)
    os.makedirs(dst, exist_ok=True)
    count = 0
    for name in os.listdir(src):
        if name == 'build' or name.endswith('.userdb') or name.startswith('backup-'):
            continue
        s, d = os.path.join(src, name), os.path.join(dst, name)
        if os.path.isdir(s):
            shutil.copytree(s, d, dirs_exist_ok=True)
        else:
            shutil.copy2(s, d)
        count += 1
    return count


def ensure_favorite(profile, word, code):
    path = os.path.join(profile, 'cn_dicts', 'favorites.dict.yaml')
    text = ''
    if os.path.exists(path):
        with open(path, 'r', encoding='utf-8') as f:
            text = f.read()
    if word in text:
        return
    if text and not text.endswith('\n'):
        text += '\n'
    text += '%s\t%s\t100000\n' % (word, code)
    with open(path, 'w', encoding='utf-8', newline='') as f:
        f.write(text)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--rime-dll', required=True, help='要被验证的 rime.dll（Nova 版才行）')
    ap.add_argument('--shared-dir', required=True, help='Weasel 的 data 目录')
    ap.add_argument('--profile', required=True, help='%%APPDATA%% 下的 Rime 用户目录（只读复制）')
    ap.add_argument('--prebuilt', default=None, help='已编译好的 build 目录，默认 <profile>/build')
    ap.add_argument('--work', default=None, help='临时 user_data_dir')
    ap.add_argument('--favorite-code', default='998877')
    ap.add_argument('--favorite-word', default='QA测试词')
    args = ap.parse_args()

    profile_copy = args.work or os.path.join(os.environ.get('TEMP', '.'), 'rime_key_qa_user')
    prebuilt = args.prebuilt or os.path.join(os.path.abspath(args.profile), 'build')
    copied = copy_profile(os.path.abspath(args.profile), profile_copy)
    ensure_favorite(profile_copy, args.favorite_word, args.favorite_code)
    os.makedirs(os.path.join(profile_copy, 'log'), exist_ok=True)
    print('profile 副本: %s（%d 项）  prebuilt: %s' % (profile_copy, copied, prebuilt))

    os.add_dll_directory(os.path.dirname(os.path.abspath(args.rime_dll)))
    dll = ctypes.WinDLL(args.rime_dll)
    dll.rime_get_api.restype = POINTER(RimeApi)
    api = dll.rime_get_api().contents

    setup = slot(api, 0, None, POINTER(RimeTraits))
    initialize = slot(api, 2, None, POINTER(RimeTraits))
    finalize = slot(api, 3, None)
    create_session = slot(api, 13, c_size_t)
    destroy_session = slot(api, 15, c_int, c_size_t)
    process_key = slot(api, 18, c_int, c_size_t, c_int, c_int)
    get_commit = slot(api, 21, c_int, c_size_t, POINTER(RimeCommit))
    free_commit = slot(api, 22, c_int, POINTER(RimeCommit))
    get_context = slot(api, 23, c_int, c_size_t, POINTER(RimeContext))
    free_context = slot(api, 24, c_int, POINTER(RimeContext))
    select_schema = slot(api, 34, c_int, c_size_t, c_char_p)
    get_input = slot(api, 69, c_char_p, c_size_t)
    get_version = slot(api, 72, c_char_p)
    print('librime:', get_version().decode())

    tr = RimeTraits()
    tr.data_size = ctypes.sizeof(RimeTraits) - 4
    tr.shared_data_dir = os.path.abspath(args.shared_dir).encode()
    tr.user_data_dir = os.path.abspath(profile_copy).encode()
    tr.distribution_name = b'Weasel'
    tr.distribution_code_name = b'weasel'
    tr.distribution_version = b'0.17.4'
    tr.app_name = b'rime.qa'
    tr.modules = None
    tr.min_log_level = 2
    tr.log_dir = os.path.join(profile_copy, 'log').encode()
    tr.prebuilt_data_dir = os.path.abspath(prebuilt).encode()
    tr.staging_dir = os.path.join(profile_copy, 'build').encode()
    setup(byref(tr))
    initialize(byref(tr))

    state = {'sid': None, 'last': 0.0}

    def fresh():
        if state['sid']:
            destroy_session(state['sid'])
        s = create_session()
        select_schema(s, b'rime_ice')
        state['sid'] = s
        return s

    def tap(s, kc):
        gap = time.time() - state['last']
        if gap < KEY_GAP:
            time.sleep(KEY_GAP - gap)
        state['last'] = time.time()
        handled = bool(process_key(s, kc, 0))
        raw = get_input(s)
        return handled, (raw.decode() if raw else '')

    def commit_of(s):
        c = RimeCommit()
        c.data_size = ctypes.sizeof(RimeCommit) - 4
        if get_commit(s, byref(c)):
            text = c.text.decode() if c.text else ''
            free_commit(byref(c))
            return text
        return ''

    def candidates_of(s, limit=5):
        ctx = RimeContext()
        ctx.data_size = ctypes.sizeof(RimeContext) - 4
        out = []
        if get_context(s, byref(ctx)):
            for i in range(min(ctx.menu.num_candidates, limit)):
                cand = ctx.menu.candidates[i]
                out.append(cand.text.decode() if cand.text else '')
            free_context(byref(ctx))
        return out

    results = []

    def case(name, keys, expect_input='', expect_handled=False, expect_commit=''):
        s = fresh()
        log = []
        for kc in keys:
            log.append(tap(s, kc))
        commit = commit_of(s)
        ok = (log[-1][0] == expect_handled and log[-1][1] == expect_input
              and commit == expect_commit)
        results.append((ok, name))
        print(('PASS ' if ok else 'FAIL ') + name
              + ' | 末键 handled=' + str(log[-1][0]) + ' input=' + repr(log[-1][1])
              + ' commit=' + repr(commit))
        return ok

    case('裸数字 1 直通（不进组合）', [0x31])
    case('裸数字 131 直通', [0x31, 0x33, 0x31])
    case('裸数字 2026 直通', [0x32, 0x30, 0x32, 0x36])
    case('裸数字 0 直通', [0x30])
    case('空输入 Return 直通', [RET])
    case('空输入 KP_Enter 直通', [KP_ENTER])
    case('1+回车+3+回车 连续直通', [0x31, RET, 0x33, RET])
    case('单独减号 = 上屏减号', [MINUS], expect_handled=True, expect_commit='-')
    case('数字后减号 = 上屏减号', [0x31, 0x33, MINUS], expect_handled=True, expect_commit='-')

    s = fresh()
    for kc in [0x76, 0x66] + [ord(ch) for ch in args.favorite_code]:
        tap(s, kc)
    raw = get_input(s)
    print('v→f 后输入框:', repr(raw.decode() if raw else ''), '候选:', candidates_of(s))
    tap(s, RET)
    commit = commit_of(s)
    ok = commit == args.favorite_word
    results.append((ok, 'v→f 数字编码 + 单次回车上屏'))
    print(('PASS ' if ok else 'FAIL ') + 'v→f 编码 %s + 回车 → %r'
          % (args.favorite_code, commit))

    s = fresh()
    for kc in [0x76, 0x66, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36]:
        tap(s, kc)
    tap(s, RET)
    commit = commit_of(s)
    after = get_input(s)
    ok = commit == '' and (after or b'') == b''
    results.append((ok, 'v→f 无此编码回车不上屏并清空'))
    print(('PASS ' if ok else 'FAIL ')
          + 'v→f 无此编码 123456 | commit=' + repr(commit)
          + ' 之后输入=' + repr(after))

    finalize()
    failed = [name for ok, name in results if not ok]
    print('---')
    print('TOTAL %d  PASS %d  FAIL %d' % (len(results), len(results) - len(failed), len(failed)))
    for name in failed:
        print('FAILED:', name)
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
