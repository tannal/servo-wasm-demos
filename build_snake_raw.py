#!/usr/bin/env python3
"""
Hand-assembled WebAssembly Component Model binary emitter for Snake.
Generates `snake.wasm` directly from raw Wasm opcodes and Component Model
binary sections — NO rustc, NO clang, NO wat2wasm, NO wit-component.

Targets Servo's `servo:dom@0.1.0` world (`app`) with zero JavaScript.
"""

from pathlib import Path

# ---------------------------------------------------------------------------
# Low-level binary encoding helpers (LEB128 + vectors + sections)
# ---------------------------------------------------------------------------

def uleb(n: int) -> bytes:
    assert n >= 0
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            break
    return bytes(out)

def sleb(n: int) -> bytes:
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if (n == 0 and (b & 0x40) == 0) or (n == -1 and (b & 0x40) != 0):
            out.append(b)
            break
        out.append(b | 0x80)
    return bytes(out)

def enc_str(s: str) -> bytes:
    b = s.encode("utf-8")
    return uleb(len(b)) + b

def enc_vec(items: list[bytes]) -> bytes:
    return uleb(len(items)) + b"".join(items)

def section(sec_id: int, payload: bytes) -> bytes:
    return bytes([sec_id]) + uleb(len(payload)) + payload

# Core Wasm types
I32 = 0x7F
F64 = 0x7C
VOID = 0x40

# Core Wasm instruction helpers
def i32_const(v: int) -> bytes: return b"\x41" + sleb(v)
def local_get(i: int) -> bytes: return b"\x20" + uleb(i)
def local_set(i: int) -> bytes: return b"\x21" + uleb(i)
def local_tee(i: int) -> bytes: return b"\x22" + uleb(i)
def i32_load(off: int = 0, align: int = 2) -> bytes: return b"\x28" + uleb(align) + uleb(off)
def i32_load8_u(off: int = 0) -> bytes: return b"\x2d\x00" + uleb(off)
def i32_store(off: int = 0, align: int = 2) -> bytes: return b"\x36" + uleb(align) + uleb(off)
def i32_store8(off: int = 0) -> bytes: return b"\x3a\x00" + uleb(off)
def call(idx: int) -> bytes: return b"\x10" + uleb(idx)
def block(bt: int = VOID) -> bytes: return bytes([0x02, bt])
def loop(bt: int = VOID) -> bytes: return bytes([0x03, bt])
def if_(bt: int = VOID) -> bytes: return bytes([0x04, bt])
ELSE = b"\x05"
END = b"\x0b"
def br(l: int) -> bytes: return b"\x0c" + uleb(l)
def br_if(l: int) -> bytes: return b"\x0d" + uleb(l)
RET = b"\x0f"
DROP = b"\x1a"
EQZ = b"\x45"
EQ = b"\x46"
NE = b"\x47"
LT_S = b"\x48"
LT_U = b"\x49"
GT_S = b"\x4a"
GE_S = b"\x4e"
ADD = b"\x6a"
SUB = b"\x6b"
MUL = b"\x6c"
DIV_U = b"\x6e"
REM_U = b"\x70"
AND = b"\x71"
OR = b"\x72"
XOR = b"\x73"
SHL = b"\x74"
SHR_U = b"\x76"

def core_func_type(params: list[int], results: list[int]) -> bytes:
    return b"\x60" + uleb(len(params)) + bytes(params) + uleb(len(results)) + bytes(results)

def core_func_body(locals_spec: list[tuple[int, int]], code: bytes) -> bytes:
    loc = enc_vec([uleb(cnt) + bytes([ty]) for cnt, ty in locals_spec])
    body = loc + code + END
    return uleb(len(body)) + body

# ---------------------------------------------------------------------------
# Memory map (1 page = 64 KiB)
# ---------------------------------------------------------------------------
RETPTR      = 0x0000  # 16 bytes for result<element, string>
SCORE_BUF   = 0x0010  # 32 bytes for dynamic score text

ADDR_DIR        = 0x0100  # 0=R, 1=D, 2=L, 3=U
ADDR_NEXT_DIR   = 0x0104
ADDR_HEAD_IDX   = 0x0108  # ring index 0..399
ADDR_TAIL_IDX   = 0x010C
ADDR_SNAKE_LEN  = 0x0110
ADDR_FOOD_POS   = 0x0114  # cell index 0..399
ADDR_SCORE      = 0x0118
ADDR_BEST       = 0x011C
ADDR_STATE      = 0x0120  # 0=playing, 1=paused, 2=gameover
ADDR_RNG        = 0x0124
ADDR_SCORE_EL   = 0x0128
ADDR_STATUS_EL  = 0x012C
ADDR_TICKER_EL  = 0x0130
ADDR_HEAP_PTR   = 0x0134
ADDR_BODY_EL    = 0x0138

CELL_HANDLES = 0x0200  # 400 * 4 = 1600 bytes (0x0200..0x083F)
SNAKE_RING   = 0x0900  # 400 * 4 = 1600 bytes (0x0900..0x0F3F)
OCCUPIED     = 0x1000  # 400 * 1 = 400 bytes  (0x1000..0x118F)
STR_BASE     = 0x1200  # static strings
HEAP_BASE    = 0x4000  # cabi_realloc bump heap

GRID_W = 20
GRID_H = 20
GRID_N = GRID_W * GRID_H  # 400

# ---------------------------------------------------------------------------
# Build static string table in linear memory
# ---------------------------------------------------------------------------
CSS = (
    "*{box-sizing:border-box;margin:0;padding:0}"
    "body{background:#0b1020;color:#e2e8f0;font-family:system-ui,-apple-system,sans-serif;"
    "min-height:100vh;display:flex;align-items:center;justify-content:center;outline:none}"
    ".wrap{display:flex;flex-direction:column;align-items:center;gap:12px;padding:18px;"
    "background:#11182c;border:1px solid #1e293b;border-radius:16px;"
    "box-shadow:0 20px 50px rgba(0,0,0,.45)}"
    ".top{width:400px;display:flex;align-items:center;justify-content:space-between}"
    ".title{font-size:18px;font-weight:800;letter-spacing:.5px;color:#38bdf8}"
    ".badge{font-size:11px;padding:2px 8px;border-radius:99px;background:#1e293b;color:#94a3b8}"
    ".hud{width:400px;display:flex;align-items:center;justify-content:space-between;"
    "font-size:14px;font-weight:600}"
    ".st{color:#34d399}"
    ".btn{background:#2563eb;color:#fff;border:none;border-radius:8px;padding:6px 12px;"
    "font-size:13px;font-weight:600;cursor:pointer}"
    ".btn:hover{background:#3b82f6}"
    ".board{display:grid;grid-template-columns:repeat(20,19px);grid-template-rows:repeat(20,19px);"
    "gap:1px;background:#0f172a;padding:4px;border-radius:10px;border:1px solid #1e293b}"
    ".c{width:19px;height:19px;background:#151f38;border-radius:3px}"
    ".s{background:#22c55e;border-radius:4px}"
    ".h{background:#4ade80;border-radius:5px;box-shadow:0 0 8px #4ade80}"
    ".f{background:#f43f5e;border-radius:50%;box-shadow:0 0 8px #f43f5e}"
    ".hint{font-size:12px;color:#64748b}"
    "@keyframes tk{0%{opacity:.99}100%{opacity:1}}"
    "#tk{width:1px;height:1px;position:fixed;pointer-events:none;"
    "animation:tk 125ms linear infinite}"
    ".paused{animation-play-state:paused!important}"
)

STRINGS: dict[str, tuple[int, int]] = {}
STR_BLOB = bytearray()

def add_str(key: str, text: str) -> tuple[int, int]:
    off = STR_BASE + len(STR_BLOB)
    b = text.encode("utf-8")
    STR_BLOB.extend(b)
    STRINGS[key] = (off, len(b))
    return off, len(b)

for k, v in [
    ("style", "style"),
    ("css", CSS),
    ("div", "div"),
    ("button", "button"),
    ("class", "class"),
    ("id", "id"),
    ("tabindex", "tabindex"),
    ("0", "0"),
    ("wrap", "wrap"),
    ("top", "top"),
    ("title", "title"),
    ("title_txt", "SNAKE"),
    ("badge", "badge"),
    ("badge_txt", "Raw Wasm Component • 0 JS"),
    ("hud", "hud"),
    ("st", "st"),
    ("btn", "btn"),
    ("restart_txt", "Restart"),
    ("board", "board"),
    ("c", "c"),
    ("cs", "c s"),
    ("ch", "c h"),
    ("cf", "c f"),
    ("hint", "hint"),
    ("hint_txt", "Arrows / WASD: Move  •  Space: Pause  •  R: Restart"),
    ("tk", "tk"),
    ("paused", "paused"),
    ("empty", ""),
    ("playing", "PLAYING"),
    ("paused_txt", "PAUSED"),
    ("gameover", "GAME OVER (R)"),
    ("keydown", "keydown"),
    ("key", "key"),
    ("click", "click"),
    ("restart", "restart"),
    ("animiter", "animationiteration"),
    ("tick", "tick"),
    ("score_pfx", "Score: "),
    ("best_pfx", "   Best: "),
]:
    add_str(k, v)

def push_str(key: str) -> bytes:
    off, ln = STRINGS[key]
    return i32_const(off) + i32_const(ln)

# ---------------------------------------------------------------------------
# Core Module 0: Memory + cabi_realloc (instantiated first so canon lower works)
# ---------------------------------------------------------------------------
def build_mem_module() -> bytes:
    # Type 0: (i32, i32, i32, i32) -> i32
    types = enc_vec([core_func_type([I32, I32, I32, I32], [I32])])
    funcs = enc_vec([uleb(0)])
    # Memory: min 1 page (64 KiB)
    mems = enc_vec([b"\x00\x01"])
    exports = enc_vec([
        enc_str("memory") + b"\x02" + uleb(0),
        enc_str("cabi_realloc") + b"\x00" + uleb(0),
    ])

    # cabi_realloc(old_ptr:0, old_size:1, align:2, new_size:3) -> i32
    # local 4 = cur, local 5 = aligned
    code = b"".join([
        # cur = load(ADDR_HEAP_PTR); if cur == 0 { cur = HEAP_BASE }
        i32_const(ADDR_HEAP_PTR), i32_load(), local_tee(4),
        EQZ, if_(),
            i32_const(HEAP_BASE), local_set(4),
        END,
        # mask = align - 1; aligned = (cur + mask) & (~mask)
        local_get(4), local_get(2), i32_const(1), SUB, ADD,
        local_get(2), i32_const(1), SUB, i32_const(-1), XOR, AND,
        local_tee(5),
        # next = aligned + new_size; store(ADDR_HEAP_PTR, next)
        i32_const(ADDR_HEAP_PTR),
        local_get(5), local_get(3), ADD,
        i32_store(),
        # return aligned
        local_get(5),
        # drop unused tee
        # wait: local_tee(5) left aligned on stack! Let's keep stack clean:
    ])
    # Clean stack version of cabi_realloc:
    code = b"".join([
        i32_const(ADDR_HEAP_PTR), i32_load(), local_set(4),
        local_get(4), EQZ, if_(),
            i32_const(HEAP_BASE), local_set(4),
        END,
        # aligned = (cur + align - 1) & ~(align - 1)
        local_get(4), local_get(2), ADD, i32_const(1), SUB,
        i32_const(0), local_get(2), SUB, AND,
        local_set(5),
        i32_const(ADDR_HEAP_PTR), local_get(5), local_get(3), ADD, i32_store(),
        local_get(5),
    ])
    bodies = enc_vec([core_func_body([(2, I32)], code)])

    return (
        b"\x00asm\x01\x00\x00\x00"
        + section(1, types)
        + section(3, funcs)
        + section(5, mems)
        + section(7, exports)
        + section(10, bodies)
    )

# ---------------------------------------------------------------------------
# Core Module 1: Complete Snake Game
# ---------------------------------------------------------------------------
def build_snake_module() -> bytes:
    # Function indices:
    # Imports (0..7):
    F_CREATE_EL   = 0  # (ptr, len, retptr) -> ()
    F_GET_BODY    = 1  # (retptr) -> ()
    F_GET_HEAD    = 2  # (retptr) -> ()
    F_SET_ATTR    = 3  # (self, nptr, nlen, vptr, vlen) -> ()
    F_APPEND      = 4  # (self, child) -> ()
    F_SET_TEXT    = 5  # (self, ptr, len) -> ()
    F_ADD_LIST    = 6  # (self, eptr, elen, hptr, hlen) -> ()
    F_FOCUS       = 7  # (self) -> ()
    # Defined functions (8..17):
    F_MK_EL       = 8   # (tag_ptr, tag_len) -> i32 handle
    F_SET_CELL    = 9   # (idx, cls_ptr, cls_len) -> ()
    F_WRITE_U32   = 10  # (dst, val) -> new_dst
    F_UPDATE_HUD  = 11  # () -> ()
    F_SPAWN_FOOD  = 12  # () -> ()
    F_RESET_GAME  = 13  # () -> ()
    F_STEP_GAME   = 14  # () -> ()
    F_RUN         = 15  # () -> ()
    F_ON_EVENT    = 16  # (10*i32, 2*f64) -> ()
    F_ON_FETCH    = 17  # (8*i32) -> ()

    # Core function types
    T_I32x3_V    = 0  # (i32, i32, i32) -> ()
    T_I32_V      = 1  # (i32) -> ()
    T_I32x5_V    = 2  # (i32, i32, i32, i32, i32) -> ()
    T_I32x2_V    = 3  # (i32, i32) -> ()
    T_I32x2_I32  = 4  # (i32, i32) -> i32
    T_V_V        = 5  # () -> ()
    T_ON_EVENT   = 6  # (10*i32, 2*f64) -> ()
    T_ON_FETCH   = 7  # (8*i32) -> ()

    types = enc_vec([
        core_func_type([I32, I32, I32], []),
        core_func_type([I32], []),
        core_func_type([I32, I32, I32, I32, I32], []),
        core_func_type([I32, I32], []),
        core_func_type([I32, I32], [I32]),
        core_func_type([], []),
        core_func_type([I32]*10 + [F64, F64], []),
        core_func_type([I32]*8, []),
    ])

    imports = enc_vec([
        enc_str("env") + enc_str("memory") + b"\x02\x00\x01",
        enc_str("dom") + enc_str("create-element") + b"\x00" + uleb(T_I32x3_V),
        enc_str("dom") + enc_str("get-body") + b"\x00" + uleb(T_I32_V),
        enc_str("dom") + enc_str("get-head") + b"\x00" + uleb(T_I32_V),
        enc_str("dom") + enc_str("set-attribute") + b"\x00" + uleb(T_I32x5_V),
        enc_str("dom") + enc_str("append-child") + b"\x00" + uleb(T_I32x2_V),
        enc_str("dom") + enc_str("set-text-content") + b"\x00" + uleb(T_I32x3_V),
        enc_str("dom") + enc_str("add-event-listener") + b"\x00" + uleb(T_I32x5_V),
        enc_str("dom") + enc_str("focus") + b"\x00" + uleb(T_I32_V),
    ])

    func_type_idxs = enc_vec([
        uleb(T_I32x2_I32),  # F_MK_EL
        uleb(T_I32x3_V),    # F_SET_CELL
        uleb(T_I32x2_I32),  # F_WRITE_U32
        uleb(T_V_V),        # F_UPDATE_HUD
        uleb(T_V_V),        # F_SPAWN_FOOD
        uleb(T_V_V),        # F_RESET_GAME
        uleb(T_V_V),        # F_STEP_GAME
        uleb(T_V_V),        # F_RUN
        uleb(T_ON_EVENT),   # F_ON_EVENT
        uleb(T_ON_FETCH),   # F_ON_FETCH
    ])

    exports = enc_vec([
        enc_str("run") + b"\x00" + uleb(F_RUN),
        enc_str("on-event") + b"\x00" + uleb(F_ON_EVENT),
        enc_str("on-fetch") + b"\x00" + uleb(F_ON_FETCH),
    ])

    def load_g(addr: int) -> bytes: return i32_const(addr) + i32_load()
    def store_g(addr: int, val_code: bytes) -> bytes: return i32_const(addr) + val_code + i32_store()

    # Helper: F_MK_EL(tag_ptr:0, tag_len:1) -> i32 handle
    body_mk_el = core_func_body([], b"".join([
        local_get(0), local_get(1), i32_const(RETPTR), call(F_CREATE_EL),
        i32_const(RETPTR + 4), i32_load(),
    ]))

    # Helper: F_SET_CELL(idx:0, cls_ptr:1, cls_len:2)
    body_set_cell = core_func_body([], b"".join([
        i32_const(CELL_HANDLES), local_get(0), i32_const(2), SHL, ADD, i32_load(),
        push_str("class"),
        local_get(1), local_get(2),
        call(F_SET_ATTR),
    ]))

    # Helper: F_WRITE_U32(dst:0, val:1) -> new_dst
    # Writes up to 3 digits (0..999) into dst
    # locals: 2=h, 3=t, 4=o
    body_write_u32 = core_func_body([(3, I32)], b"".join([
        local_get(1), i32_const(100), DIV_U, local_set(2),
        local_get(1), i32_const(10), DIV_U, i32_const(10), REM_U, local_set(3),
        local_get(1), i32_const(10), REM_U, local_set(4),
        local_get(2), if_(),
            local_get(0), local_get(2), i32_const(48), ADD, i32_store8(),
            local_get(0), i32_const(1), ADD, local_set(0),
        END,
        local_get(2), local_get(3), OR, if_(),
            local_get(0), local_get(3), i32_const(48), ADD, i32_store8(),
            local_get(0), i32_const(1), ADD, local_set(0),
        END,
        local_get(0), local_get(4), i32_const(48), ADD, i32_store8(),
        local_get(0), i32_const(1), ADD,
    ]))

    # Helper: F_UPDATE_HUD()
    # Builds "Score: X   Best: Y" in SCORE_BUF and updates score_el & status_el
    # locals: 0=dst, 1=i, 2=st
    def copy_str_to_dst(key: str) -> bytes:
        off, ln = STRINGS[key]
        return b"".join([
            i32_const(0), local_set(1),
            loop(),
                local_get(0),
                i32_const(off), local_get(1), ADD, i32_load8_u(),
                i32_store8(),
                local_get(0), i32_const(1), ADD, local_set(0),
                local_get(1), i32_const(1), ADD, local_tee(1),
                i32_const(ln), LT_U, br_if(0),
            END,
        ])

    body_update_hud = core_func_body([(3, I32)], b"".join([
        i32_const(SCORE_BUF), local_set(0),
        copy_str_to_dst("score_pfx"),
        local_get(0), load_g(ADDR_SCORE), call(F_WRITE_U32), local_set(0),
        copy_str_to_dst("best_pfx"),
        local_get(0), load_g(ADDR_BEST), call(F_WRITE_U32), local_set(0),
        load_g(ADDR_SCORE_EL), i32_const(SCORE_BUF), local_get(0), i32_const(SCORE_BUF), SUB, call(F_SET_TEXT),

        # Update status text + ticker animation play state
        load_g(ADDR_STATE), local_set(2),
        local_get(2), EQZ, if_(),
            load_g(ADDR_STATUS_EL), push_str("playing"), call(F_SET_TEXT),
            load_g(ADDR_TICKER_EL), push_str("class"), push_str("empty"), call(F_SET_ATTR),
        ELSE,
            local_get(2), i32_const(1), EQ, if_(),
                load_g(ADDR_STATUS_EL), push_str("paused_txt"), call(F_SET_TEXT),
                load_g(ADDR_TICKER_EL), push_str("class"), push_str("paused"), call(F_SET_ATTR),
            ELSE,
                load_g(ADDR_STATUS_EL), push_str("gameover"), call(F_SET_TEXT),
                load_g(ADDR_TICKER_EL), push_str("class"), push_str("paused"), call(F_SET_ATTR),
            END,
        END,
    ]))

    # Helper: F_SPAWN_FOOD()
    # xorshift32 rng, probe linearly from rng % 400 until empty cell found
    # locals: 0=x, 1=pos, 2=tries
    body_spawn_food = core_func_body([(3, I32)], b"".join([
        load_g(ADDR_RNG), local_set(0),
        local_get(0), local_get(0), i32_const(13), SHL, XOR, local_set(0),
        local_get(0), local_get(0), i32_const(17), SHR_U, XOR, local_set(0),
        local_get(0), local_get(0), i32_const(5), SHL, XOR, local_set(0),
        store_g(ADDR_RNG, local_get(0)),
        local_get(0), i32_const(GRID_N), REM_U, local_set(1),
        i32_const(0), local_set(2),
        block(),
            loop(),
                i32_const(OCCUPIED), local_get(1), ADD, i32_load8_u(), EQZ, if_(),
                    store_g(ADDR_FOOD_POS, local_get(1)),
                    local_get(1), push_str("cf"), call(F_SET_CELL),
                    br(2),
                END,
                local_get(1), i32_const(1), ADD, i32_const(GRID_N), REM_U, local_set(1),
                local_get(2), i32_const(1), ADD, local_tee(2),
                i32_const(GRID_N), LT_U, br_if(0),
            END,
        END,
    ]))

    # Helper: F_RESET_GAME()
    # Clears all 400 cells, spawns 3-segment snake at row 10 cols 8,9,10 moving Right
    # locals: 0=i
    body_reset_game = core_func_body([(1, I32)], b"".join([
        i32_const(0), local_set(0),
        loop(),
            i32_const(OCCUPIED), local_get(0), ADD, i32_const(0), i32_store8(),
            local_get(0), push_str("c"), call(F_SET_CELL),
            local_get(0), i32_const(1), ADD, local_tee(0),
            i32_const(GRID_N), LT_U, br_if(0),
        END,
        store_g(ADDR_DIR, i32_const(0)),
        store_g(ADDR_NEXT_DIR, i32_const(0)),
        store_g(ADDR_TAIL_IDX, i32_const(0)),
        store_g(ADDR_HEAD_IDX, i32_const(2)),
        store_g(ADDR_SNAKE_LEN, i32_const(3)),
        store_g(ADDR_SCORE, i32_const(0)),
        store_g(ADDR_STATE, i32_const(0)),

        # ring[0]=208, ring[1]=209, ring[2]=210
        i32_const(SNAKE_RING + 0), i32_const(208), i32_store(),
        i32_const(SNAKE_RING + 4), i32_const(209), i32_store(),
        i32_const(SNAKE_RING + 8), i32_const(210), i32_store(),
        i32_const(OCCUPIED + 208), i32_const(1), i32_store8(),
        i32_const(OCCUPIED + 209), i32_const(1), i32_store8(),
        i32_const(OCCUPIED + 210), i32_const(1), i32_store8(),
        i32_const(208), push_str("cs"), call(F_SET_CELL),
        i32_const(209), push_str("cs"), call(F_SET_CELL),
        i32_const(210), push_str("ch"), call(F_SET_CELL),

        call(F_SPAWN_FOOD),
        call(F_UPDATE_HUD),
        load_g(ADDR_BODY_EL), call(F_FOCUS),
    ]))

    # Helper: F_STEP_GAME()
    # locals: 0=dir, 1=head_pos, 2=hx, 3=hy, 4=new_pos, 5=ate, 6=tail_pos, 7=new_head_idx
    body_step_game = core_func_body([(8, I32)], b"".join([
        # Only tick when state == 0 (playing)
        load_g(ADDR_STATE), if_(), RET, END,

        # dir = next_dir; store dir
        load_g(ADDR_NEXT_DIR), local_tee(0),
        i32_const(ADDR_DIR), local_get(0), i32_store(), DROP,

        # head_pos = SNAKE_RING[head_idx]
        i32_const(SNAKE_RING), load_g(ADDR_HEAD_IDX), i32_const(2), SHL, ADD, i32_load(), local_set(1),
        local_get(1), i32_const(GRID_W), REM_U, local_set(2),  # hx
        local_get(1), i32_const(GRID_W), DIV_U, local_set(3),  # hy

        # Move (hx, hy) by dir (0=R, 1=D, 2=L, 3=U)
        local_get(0), EQZ, if_(),
            local_get(2), i32_const(1), ADD, local_set(2),
        ELSE,
            local_get(0), i32_const(1), EQ, if_(),
                local_get(3), i32_const(1), ADD, local_set(3),
            ELSE,
                local_get(0), i32_const(2), EQ, if_(),
                    local_get(2), i32_const(1), SUB, local_set(2),
                ELSE,
                    local_get(3), i32_const(1), SUB, local_set(3),
                END,
            END,
        END,

        # Wall collision check: hx < 0 || hx >= 20 || hy < 0 || hy >= 20
        local_get(2), i32_const(0), LT_S,
        local_get(2), i32_const(GRID_W), GE_S, OR,
        local_get(3), i32_const(0), LT_S, OR,
        local_get(3), i32_const(GRID_H), GE_S, OR,
        if_(),
            store_g(ADDR_STATE, i32_const(2)),
            call(F_UPDATE_HUD),
            RET,
        END,

        # new_pos = hy * 20 + hx
        local_get(3), i32_const(GRID_W), MUL, local_get(2), ADD, local_set(4),

        # ate = (new_pos == food_pos)
        local_get(4), load_g(ADDR_FOOD_POS), EQ, local_set(5),

        # If not eating, pop tail BEFORE self-collision check (so chasing own tail is valid!)
        local_get(5), EQZ, if_(),
            i32_const(SNAKE_RING), load_g(ADDR_TAIL_IDX), i32_const(2), SHL, ADD, i32_load(), local_set(6),
            i32_const(OCCUPIED), local_get(6), ADD, i32_const(0), i32_store8(),
            local_get(6), push_str("c"), call(F_SET_CELL),
            store_g(ADDR_TAIL_IDX, load_g(ADDR_TAIL_IDX) + i32_const(1) + ADD + i32_const(GRID_N) + REM_U),
        END,

        # Self-collision check
        i32_const(OCCUPIED), local_get(4), ADD, i32_load8_u(), if_(),
            store_g(ADDR_STATE, i32_const(2)),
            call(F_UPDATE_HUD),
            RET,
        END,

        # Old head becomes normal body segment
        local_get(1), push_str("cs"), call(F_SET_CELL),

        # Push new head onto ring
        load_g(ADDR_HEAD_IDX), i32_const(1), ADD, i32_const(GRID_N), REM_U, local_set(7),
        store_g(ADDR_HEAD_IDX, local_get(7)),
        i32_const(SNAKE_RING), local_get(7), i32_const(2), SHL, ADD, local_get(4), i32_store(),
        i32_const(OCCUPIED), local_get(4), ADD, i32_const(1), i32_store8(),
        local_get(4), push_str("ch"), call(F_SET_CELL),

        # If ate: score++, update best, spawn food, update HUD
        local_get(5), if_(),
            store_g(ADDR_SCORE, load_g(ADDR_SCORE) + i32_const(1) + ADD),
            load_g(ADDR_SCORE), load_g(ADDR_BEST), GT_S, if_(),
                store_g(ADDR_BEST, load_g(ADDR_SCORE)),
            END,
            call(F_SPAWN_FOOD),
            call(F_UPDATE_HUD),
        END,
    ]))

    # Exported: F_RUN()
    # locals: 0=head, 1=body, 2=style_el, 3=wrap, 4=top, 5=tmp, 6=hud, 7=board, 8=i, 9=cell
    body_run = core_func_body([(10, I32)], b"".join([
        # Init rng & heap_ptr
        store_g(ADDR_RNG, i32_const(0x13579BDF)),
        store_g(ADDR_BEST, i32_const(0)),
        store_g(ADDR_HEAP_PTR, i32_const(HEAP_BASE)),

        # head = get_head()
        i32_const(RETPTR), call(F_GET_HEAD),
        i32_const(RETPTR + 4), i32_load(), local_set(0),

        # body = get_body()
        i32_const(RETPTR), call(F_GET_BODY),
        i32_const(RETPTR + 4), i32_load(), local_tee(1),
        i32_const(ADDR_BODY_EL), local_get(1), i32_store(), DROP,

        # Inject <style> into <head>
        push_str("style"), call(F_MK_EL), local_set(2),
        local_get(2), push_str("css"), call(F_SET_TEXT),
        local_get(0), local_get(2), call(F_APPEND),

        # Make body focusable and listen to keydown
        local_get(1), push_str("tabindex"), push_str("0"), call(F_SET_ATTR),
        local_get(1), push_str("keydown"), push_str("key"), call(F_ADD_LIST),

        # wrap = <div class="wrap">
        push_str("div"), call(F_MK_EL), local_set(3),
        local_get(3), push_str("class"), push_str("wrap"), call(F_SET_ATTR),
        local_get(1), local_get(3), call(F_APPEND),

        # top = <div class="top"> with title & badge
        push_str("div"), call(F_MK_EL), local_set(4),
        local_get(4), push_str("class"), push_str("top"), call(F_SET_ATTR),
        local_get(3), local_get(4), call(F_APPEND),

        push_str("div"), call(F_MK_EL), local_set(5),
        local_get(5), push_str("class"), push_str("title"), call(F_SET_ATTR),
        local_get(5), push_str("title_txt"), call(F_SET_TEXT),
        local_get(4), local_get(5), call(F_APPEND),

        push_str("div"), call(F_MK_EL), local_set(5),
        local_get(5), push_str("class"), push_str("badge"), call(F_SET_ATTR),
        local_get(5), push_str("badge_txt"), call(F_SET_TEXT),
        local_get(4), local_get(5), call(F_APPEND),

        # hud = <div class="hud"> with score_el, status_el, restart button
        push_str("div"), call(F_MK_EL), local_set(6),
        local_get(6), push_str("class"), push_str("hud"), call(F_SET_ATTR),
        local_get(3), local_get(6), call(F_APPEND),

        push_str("div"), call(F_MK_EL), local_set(5),
        store_g(ADDR_SCORE_EL, local_get(5)),
        local_get(6), local_get(5), call(F_APPEND),

        push_str("div"), call(F_MK_EL), local_set(5),
        local_get(5), push_str("class"), push_str("st"), call(F_SET_ATTR),
        store_g(ADDR_STATUS_EL, local_get(5)),
        local_get(6), local_get(5), call(F_APPEND),

        push_str("button"), call(F_MK_EL), local_set(5),
        local_get(5), push_str("class"), push_str("btn"), call(F_SET_ATTR),
        local_get(5), push_str("restart_txt"), call(F_SET_TEXT),
        local_get(5), push_str("click"), push_str("restart"), call(F_ADD_LIST),
        local_get(6), local_get(5), call(F_APPEND),

        # board = <div class="board"> with 400 cells
        push_str("div"), call(F_MK_EL), local_set(7),
        local_get(7), push_str("class"), push_str("board"), call(F_SET_ATTR),
        local_get(3), local_get(7), call(F_APPEND),

        i32_const(0), local_set(8),
        loop(),
            push_str("div"), call(F_MK_EL), local_set(9),
            i32_const(CELL_HANDLES), local_get(8), i32_const(2), SHL, ADD, local_get(9), i32_store(),
            local_get(7), local_get(9), call(F_APPEND),
            local_get(8), i32_const(1), ADD, local_tee(8),
            i32_const(GRID_N), LT_U, br_if(0),
        END,

        # hint text
        push_str("div"), call(F_MK_EL), local_set(5),
        local_get(5), push_str("class"), push_str("hint"), call(F_SET_ATTR),
        local_get(5), push_str("hint_txt"), call(F_SET_TEXT),
        local_get(3), local_get(5), call(F_APPEND),

        # CSS @keyframes game-loop ticker <div id="tk">
        push_str("div"), call(F_MK_EL), local_set(5),
        local_get(5), push_str("id"), push_str("tk"), call(F_SET_ATTR),
        local_get(5), push_str("animiter"), push_str("tick"), call(F_ADD_LIST),
        store_g(ADDR_TICKER_EL, local_get(5)),
        local_get(1), local_get(5), call(F_APPEND),

        call(F_RESET_GAME),
        local_get(1), call(F_FOCUS),
    ]))

    # Exported: F_ON_EVENT(
    #   0:hid_ptr, 1:hid_len, 2:ev_ptr, 3:ev_len, 4:key_ptr, 5:key_len,
    #   6:val_ptr, 7:val_len, 8:checked, 9:shift, 10:cx, 11:cy
    # )
    # locals: 12=c0, 13=k0, 14=k5, 15=cur_dir
    body_on_event = core_func_body([(4, I32)], b"".join([
        local_get(1), EQZ, if_(),
            store_g(ADDR_HEAP_PTR, i32_const(HEAP_BASE)),
            RET,
        END,

        # Dispatch on first byte of handler-id: 't'=tick, 'r'=restart, 'k'=key
        local_get(0), i32_load8_u(), local_set(12),

        local_get(12), i32_const(ord('t')), EQ, if_(),
            store_g(ADDR_HEAP_PTR, i32_const(HEAP_BASE)),
            call(F_STEP_GAME),
            RET,
        END,

        local_get(12), i32_const(ord('r')), EQ, if_(),
            store_g(ADDR_HEAP_PTR, i32_const(HEAP_BASE)),
            call(F_RESET_GAME),
            RET,
        END,

        local_get(12), i32_const(ord('k')), EQ, if_(),
            local_get(5), EQZ, if_(),
                store_g(ADDR_HEAP_PTR, i32_const(HEAP_BASE)),
                RET,
            END,
            local_get(4), i32_load8_u(), local_set(13),
            local_get(5), i32_const(7), GE_S, if_(),
                local_get(4), i32_const(5), ADD, i32_load8_u(), local_set(14),
            END,
            store_g(ADDR_HEAP_PTR, i32_const(HEAP_BASE)),
            load_g(ADDR_DIR), local_set(15),

            # Space (' ') -> toggle pause (if not game over)
            local_get(13), i32_const(ord(' ')), EQ, if_(),
                load_g(ADDR_STATE), EQZ, if_(),
                    store_g(ADDR_STATE, i32_const(1)),
                    call(F_UPDATE_HUD),
                ELSE,
                    load_g(ADDR_STATE), i32_const(1), EQ, if_(),
                        store_g(ADDR_STATE, i32_const(0)),
                        call(F_UPDATE_HUD),
                    END,
                END,
                RET,
            END,

            # 'r' / 'R' / 'E' (Enter) -> restart
            local_get(13), i32_const(ord('r')), EQ,
            local_get(13), i32_const(ord('R')), EQ, OR,
            local_get(13), i32_const(ord('E')), EQ, OR,
            if_(),
                call(F_RESET_GAME),
                RET,
            END,

            # Arrow* (starts with 'A' and len >= 7): inspect byte 5 ('U','D','L','R')
            local_get(13), i32_const(ord('A')), EQ,
            local_get(5), i32_const(7), GE_S, AND,
            if_(),
                # ArrowRight ('R') -> dir 0 (if cur_dir != 2)
                local_get(14), i32_const(ord('R')), EQ, local_get(15), i32_const(2), NE, AND, if_(),
                    store_g(ADDR_NEXT_DIR, i32_const(0)), RET,
                END,
                # ArrowDown ('D') -> dir 1 (if cur_dir != 3)
                local_get(14), i32_const(ord('D')), EQ, local_get(15), i32_const(3), NE, AND, if_(),
                    store_g(ADDR_NEXT_DIR, i32_const(1)), RET,
                END,
                # ArrowLeft ('L') -> dir 2 (if cur_dir != 0)
                local_get(14), i32_const(ord('L')), EQ, local_get(15), i32_const(0), NE, AND, if_(),
                    store_g(ADDR_NEXT_DIR, i32_const(2)), RET,
                END,
                # ArrowUp ('U') -> dir 3 (if cur_dir != 1)
                local_get(14), i32_const(ord('U')), EQ, local_get(15), i32_const(1), NE, AND, if_(),
                    store_g(ADDR_NEXT_DIR, i32_const(3)), RET,
                END,
                RET,
            END,

            # WASD single-letter keys
            local_get(13), i32_const(ord('d')), EQ, local_get(13), i32_const(ord('D')), EQ, OR,
            local_get(15), i32_const(2), NE, AND, if_(),
                store_g(ADDR_NEXT_DIR, i32_const(0)), RET,
            END,
            local_get(13), i32_const(ord('s')), EQ, local_get(13), i32_const(ord('S')), EQ, OR,
            local_get(15), i32_const(3), NE, AND, if_(),
                store_g(ADDR_NEXT_DIR, i32_const(1)), RET,
            END,
            local_get(13), i32_const(ord('a')), EQ, local_get(13), i32_const(ord('A')), EQ, OR,
            local_get(15), i32_const(0), NE, AND, if_(),
                store_g(ADDR_NEXT_DIR, i32_const(2)), RET,
            END,
            local_get(13), i32_const(ord('w')), EQ, local_get(13), i32_const(ord('W')), EQ, OR,
            local_get(15), i32_const(1), NE, AND, if_(),
                store_g(ADDR_NEXT_DIR, i32_const(3)), RET,
            END,
        END,
    ]))

    # Exported: F_ON_FETCH(...) -> no-op
    body_on_fetch = core_func_body([], b"")

    bodies = enc_vec([
        body_mk_el,
        body_set_cell,
        body_write_u32,
        body_update_hud,
        body_spawn_food,
        body_reset_game,
        body_step_game,
        body_run,
        body_on_event,
        body_on_fetch,
    ])

    # Active data segment at STR_BASE
    data_seg = b"\x00" + i32_const(STR_BASE) + END + uleb(len(STR_BLOB)) + bytes(STR_BLOB)
    datas = enc_vec([data_seg])

    return (
        b"\x00asm\x01\x00\x00\x00"
        + section(1, types)
        + section(2, imports)
        + section(3, func_type_idxs)
        + section(7, exports)
        + section(10, bodies)
        + section(11, datas)
    )

# ---------------------------------------------------------------------------
# Component Model Wrapper (raw binary sections — NO wit-component!)
# ---------------------------------------------------------------------------
# Component value types
CV_BOOL   = 0x7F
CV_U8     = 0x7D  # Wait: let's check u8=0x7d, u16=0x7b, u32=0x79! Let's verify:
# Standard Component Model primitive valtypes:
# bool=0x7f, s8=0x7e, u8=0x7d, s16=0x7c, u16=0x7b, s32=0x7a, u32=0x79,
# s64=0x78, u64=0x77, f32=0x76, f64=0x75, char=0x74, string=0x73
CV_U8     = 0x7D
CV_U16    = 0x7B
CV_U32    = 0x79
CV_F64    = 0x75
CV_STRING = 0x73

def comp_extern_name(name: str) -> bytes:
    return b"\x00" + enc_str(name)

def comp_func_type(params: list[tuple[str, int]], result: int | None) -> bytes:
    p = enc_vec([enc_str(n) + uleb(t) for n, t in params])
    r = (b"\x00" + uleb(result)) if result is not None else b"\x01\x00"
    return b"\x40" + p + r

def build_component() -> bytes:
    mem_mod = build_mem_module()
    snake_mod = build_snake_module()

    parts = [b"\x00asm\x0d\x00\x01\x00"]

    # 1. Component Type 0: instance type for `servo:dom/document@0.1.0`
    # Inside instance type, local type indices:
    #   0: record event-data { ... }
    #   1: export "event-data" (type (eq 0))
    #   2: export "element" (type (sub resource))
    #   3: borrow<2>
    #   4: own<2>
    #   5: result<own<2>, string>
    #   6: func (tag: string) -> 5                [create-element]
    #   7: func () -> 5                           [get-body, get-head]
    #   8: func (self: 3, name: str, value: str)  [set-attribute]
    #   9: func (self: 3, child: 3)               [append-child]
    #  10: func (self: 3, text: str)              [set-text-content]
    #  11: func (self: 3, event-type: str, handler-id: str) [add-event-listener]
    #  12: func (self: 3)                         [focus]
    event_data_rec = b"\x72" + enc_vec([
        enc_str("handler-id") + bytes([CV_STRING]),
        enc_str("event-type") + bytes([CV_STRING]),
        enc_str("key")        + bytes([CV_STRING]),
        enc_str("value")      + bytes([CV_STRING]),
        enc_str("checked")    + bytes([CV_BOOL]),
        enc_str("shift")      + bytes([CV_BOOL]),
        enc_str("client-x")   + bytes([CV_F64]),
        enc_str("client-y")   + bytes([CV_F64]),
    ])

    inst_decls = [
        b"\x01" + event_data_rec,                                             # local type 0
        b"\x04" + comp_extern_name("event-data") + b"\x03\x00" + uleb(0),     # local type 1
        b"\x04" + comp_extern_name("element") + b"\x03\x01",                  # local type 2 (resource)
        b"\x01\x68" + uleb(2),                                                # local type 3: borrow<2>
        b"\x01\x69" + uleb(2),                                                # local type 4: own<2>
        b"\x01\x6a\x01" + uleb(4) + b"\x01" + bytes([CV_STRING]),             # local type 5: result<4, string>
        b"\x01" + comp_func_type([("tag", CV_STRING)], 5),                    # local type 6
        b"\x04" + comp_extern_name("create-element") + b"\x01" + uleb(6),
        b"\x01" + comp_func_type([], 5),                                      # local type 7
        b"\x04" + comp_extern_name("get-body") + b"\x01" + uleb(7),
        b"\x04" + comp_extern_name("get-head") + b"\x01" + uleb(7),
        b"\x01" + comp_func_type([("self", 3), ("name", CV_STRING), ("value", CV_STRING)], None),  # local type 8
        b"\x04" + comp_extern_name("[method]element.set-attribute") + b"\x01" + uleb(8),
        b"\x01" + comp_func_type([("self", 3), ("child", 3)], None),          # local type 9
        b"\x04" + comp_extern_name("[method]element.append-child") + b"\x01" + uleb(9),
        b"\x01" + comp_func_type([("self", 3), ("text", CV_STRING)], None),   # local type 10
        b"\x04" + comp_extern_name("[method]element.set-text-content") + b"\x01" + uleb(10),
        b"\x01" + comp_func_type([("self", 3), ("event-type", CV_STRING), ("handler-id", CV_STRING)], None), # local type 11
        b"\x04" + comp_extern_name("[method]element.add-event-listener") + b"\x01" + uleb(11),
        b"\x01" + comp_func_type([("self", 3)], None),                        # local type 12
        b"\x04" + comp_extern_name("[method]element.focus") + b"\x01" + uleb(12),
    ]
    inst_type_0 = b"\x42" + enc_vec(inst_decls)
    parts.append(section(7, enc_vec([inst_type_0])))  # comp type 0

    # 2. Import instance 0: "servo:dom/document@0.1.0" : instance(type 0)
    parts.append(section(10, enc_vec([
        comp_extern_name("servo:dom/document@0.1.0") + b"\x05" + uleb(0)
    ])))  # comp instance 0

    # 3. Embed Core Module 0 (mem_mod) and Core Module 1 (snake_mod)
    parts.append(section(1, mem_mod))    # core module 0
    parts.append(section(1, snake_mod))  # core module 1

    # 4. Instantiate Core Module 0 -> core instance 0
    parts.append(section(2, enc_vec([
        b"\x00" + uleb(0) + enc_vec([])
    ])))

    # 5. Alias memory (core mem 0) and cabi_realloc (core func 0) from core instance 0
    parts.append(section(6, enc_vec([
        b"\x00\x02\x01" + uleb(0) + enc_str("memory"),        # core mem 0
        b"\x00\x00\x01" + uleb(0) + enc_str("cabi_realloc"),  # core func 0
    ])))

    # 6. Alias the 8 imported functions + event-data type from comp instance 0
    host_funcs = [
        ("create-element", "create-element", True),
        ("get-body", "get-body", True),
        ("get-head", "get-head", True),
        ("[method]element.set-attribute", "set-attribute", True),
        ("[method]element.append-child", "append-child", False),
        ("[method]element.set-text-content", "set-text-content", True),
        ("[method]element.add-event-listener", "add-event-listener", True),
        ("[method]element.focus", "focus", False),
    ]
    # Alias comp funcs 0..7 and comp type 1 (event-data)
    aliases = [
        b"\x01\x00" + uleb(0) + enc_str(wit_name)  # comp func i
        for wit_name, _, _ in host_funcs
    ]
    aliases.append(b"\x03\x00" + uleb(0) + enc_str("event-data"))  # comp type 1
    parts.append(section(6, enc_vec(aliases)))

    # 7. Canon lower comp funcs 0..7 -> core funcs 1..8
    lowers = []
    for i, (_, _, needs_mem) in enumerate(host_funcs):
        if needs_mem:
            opts = enc_vec([b"\x00", b"\x03" + uleb(0), b"\x04" + uleb(0)])
        else:
            opts = enc_vec([])
        lowers.append(b"\x01\x00" + uleb(i) + opts)
    parts.append(section(8, enc_vec(lowers)))

    # 8. Create synthetic core instance 1 ("dom") and instantiate Core Module 1 -> core instance 2
    dom_exports = enc_vec([
        enc_str(core_name) + b"\x00" + uleb(1 + i)
        for i, (_, core_name, _) in enumerate(host_funcs)
    ])
    parts.append(section(2, enc_vec([
        b"\x01" + dom_exports,  # core instance 1
        b"\x00" + uleb(1) + enc_vec([
            enc_str("env") + b"\x12" + uleb(0),
            enc_str("dom") + b"\x12" + uleb(1),
        ]),                     # core instance 2
    ])))

    # 9. Alias exported core funcs from core instance 2 -> core funcs 9, 10, 11
    parts.append(section(6, enc_vec([
        b"\x00\x00\x01" + uleb(2) + enc_str("run"),       # core func 9
        b"\x00\x00\x01" + uleb(2) + enc_str("on-event"),  # core func 10
        b"\x00\x00\x01" + uleb(2) + enc_str("on-fetch"),  # core func 11
    ])))

    # 10. Define component types for exports:
    #   comp type 2: func () -> ()                           [run]
    #   comp type 3: func (event: type 1) -> ()              [on-event]
    #   comp type 4: list<u8>
    #   comp type 5: option<string>
    #   comp type 6: func (request-id: u32, ok: bool, status: u16, body: 4, error: 5) -> () [on-fetch]
    parts.append(section(7, enc_vec([
        comp_func_type([], None),                             # comp type 2
        comp_func_type([("event", 1)], None),                 # comp type 3
        b"\x70" + bytes([CV_U8]),                             # comp type 4: list<u8>
        b"\x6b" + bytes([CV_STRING]),                         # comp type 5: option<string>
        comp_func_type([
            ("request-id", CV_U32),
            ("ok", CV_BOOL),
            ("status", CV_U16),
            ("body", 4),
            ("error", 5),
        ], None),                                             # comp type 6
    ])))

    # 11. Canon lift core funcs 9, 10, 11 -> comp funcs 8, 9, 10
    opts_mem = enc_vec([b"\x00", b"\x03" + uleb(0), b"\x04" + uleb(0)])
    parts.append(section(8, enc_vec([
        b"\x00\x00" + uleb(9)  + enc_vec([]) + uleb(2),       # comp func 8 (run)
        b"\x00\x00" + uleb(10) + opts_mem    + uleb(3),       # comp func 9 (on-event)
        b"\x00\x00" + uleb(11) + opts_mem    + uleb(6),       # comp func 10 (on-fetch)
    ])))

    # 12. Component exports: "run", "on-event", "on-fetch"
    # Export format: <extern_name> <sort: 0x01=func> <idx> <has_ty: 0x00>
    parts.append(section(11, enc_vec([
        comp_extern_name("run")      + b"\x01" + uleb(8)  + b"\x00",
        comp_extern_name("on-event") + b"\x01" + uleb(9)  + b"\x00",
        comp_extern_name("on-fetch") + b"\x01" + uleb(10) + b"\x00",
    ])))

    return b"".join(parts)

if __name__ == "__main__":
    wasm = build_component()
    out = Path("/home/antigravity/tannal/servo-wasm-demos/snake.wasm")
    out.write_bytes(wasm)
    print(f"Wrote {out} ({len(wasm):,} bytes)")
