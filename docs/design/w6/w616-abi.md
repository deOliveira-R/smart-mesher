# W6-16 ABI: refusing a C client built against an older `smrt.h`

Design only (ruling F29 item 1d, F26 item 5). No code, no contract change. Read at `a6d8f322`, ABI `10200`.

## 0. Recommendation

**Rename the symbols, not the source.** At the break that grows `SmrtState`:

* the 18 entry points that take a caller-allocated struct, plus `smrt_open` and `smrt_ctx_new`, get the symbol
  `<name>_abi2`; `smrt.h` maps the documented name onto it with a `#define`, `smrt.f90` with its `bind` name;
* the 20 old symbols stay exported as **tombstones**: no arguments read, a message on stderr, `abort()`;
* at every later major bump the suffix follows the major (`_abi3`) and the `_abi2` names become tombstones;
* no size argument, no size field, no handshake. No instruction is added to any call.

A check *inside* an entry point cannot refuse the binaries that exist: a 10200 binary passes no size, sets no size
field and calls no handshake. Only its symbol can tell it apart.

One decision is the orchestrator's: the tombstone ends the process (section 4, variant iii-c). Section 8.

## 1. What exists

49 public exports (`src/ffi/{bundle,dag,flight,info,track}.rs`), plus `smrt_test_stub` (feature `stubs`,
`test_hooks.rs`; its only pointer is `SmrtTracker **out`, no struct). Opaque handles are library-allocated and
safe to grow: `SmrtTracker`, `SmrtCtx`, `SmrtFlight`, `SmrtBundle`.

### 1.1 Entry points that read or write a caller-allocated struct (18)

The caller allocates every one of these structs. Sizes are of ABI 10200, from `sizeof` in `smrt.h`.

| # | Entry point | Struct | Library | Handle it needs |
|---|---|---|---|---|
| 1 | `smrt_get_state` | `SmrtState` (336) | writes | ctx |
| 2 | `smrt_set_state` | `SmrtState` | reads | ctx |
| 3 | `smrt_flight_new` | `SmrtState`; `SmrtFlightOpts` (40, may be null) | reads | tracker |
| 4 | `smrt_flight_get_state` | `SmrtState` | writes | flight |
| 5 | `smrt_step` | `SmrtStep` (136) | writes | ctx |
| 6 | `smrt_peek` | `SmrtStep` | writes | ctx |
| 7 | `smrt_fire` | `SmrtStep` | writes | ctx |
| 8 | `smrt_flight_end` | `SmrtStep` (may be null) | writes | flight |
| 9 | `smrt_flight_next` | `SmrtSegment` (224, embeds `SmrtStep`) | writes | flight |
| 10 | `smrt_locate` | `SmrtLocated` (288) | writes | ctx |
| 11 | `smrt_flight_probe` | `SmrtLocated` | writes | flight |
| 12 | `smrt_flight_stop_at` | `SmrtLocated` | writes | flight |
| 13 | `smrt_closest` | `SmrtClosest` (40) | writes | ctx |
| 14 | `smrt_info` | `SmrtInfo` (176) | writes | tracker |
| 15 | `smrt_region_info` | `SmrtRegionInfo` (32) | writes | tracker |
| 16 | `smrt_node_info` | `SmrtNodeInfo` (80) | writes | tracker |
| 17 | `smrt_trace_bundle` | `SmrtRays` (56); `SmrtTraceOpts` (24, may be null) | reads | tracker |
| 18 | `smrt_trace_bundle_new` | `SmrtRays`; `SmrtTraceOpts` (may be null) | reads | tracker |

### 1.2 What can grow

All twelve public structs. `SmrtLevel` (32) sits inside `SmrtState` and `SmrtLocated` as
`levels[SMRT_MAX_LEVELS]`, so growing it or the constant changes both; `SmrtStep` sits inside `SmrtSegment`.
`SmrtState` is the one that will grow now; which fields it gains is open (F29: `w614-track.md`, `w615-flight.md`
and `w615-cut.md` list different ones), and nothing here depends on them.

### 1.3 The other caller memory (no implicit size)

* The other 31 exports take scalars, handles, fixed `double[3]`, scalar out pointers, strings, or arrays with a
  length or `cap`. No struct.
* The bundle word buffer (`smrt_trace_bundle`, `smrt_bundle_words`) carries magic `SMRTBNDL` and `VERSION = 1`
  in words 0 and 1 (`bundle.rs`). A reader must check them; it is its own versioning and is not touched here.
* The `.smrt` image is a file, validated by the loader.

### 1.4 Clients in the repository

`smrt.hpp`; `tools/w3b_driver.c` (compiled by `sm-cli` `milestone_w3b.rs`); the C embedded in `sm-cli`
`milestone_w4_regions.rs`; the crate's C, C++ and Fortran tests and `rt_capi_bench`. All are built from source
against the current header, so under the recommendation none needs an edit. A search of `crates`, `tools` and
`.github` for `ctypes|CDLL|dlopen|dlsym|libloading` and for hand-declared `extern "C"` blocks naming `smrt_`
finds nothing. `bench/run_bench.sh` reaches the C ABI only through the `rt_capi_bench` example; the DAGMC driver
in `bench/dagmc/` does not call it. `sm-rt-api/src/lib.rs` has a
documentation sketch of a C surface that no longer matches `smrt.h` (frozen crate; an orchestrator item, not
needed for this design).

## 2. The case that matters, for each alternative

"Today's binary" was built against 10200 and runs with the grown library. "Next binary" was built against the
grown (2.0) header and runs with a later 3.0 library.

| Alternative | Today's binary, 2.0 library | Next binary, 3.0 library | New binary, old library | Per call |
|---|---|---|---|---|
| (i) size argument, **same names** | **Unsafe.** The size the library reads is a register or stack slot the caller never set. Almost always refused, never guaranteed; a chance match writes past the buffer | Clean status `-102` | Old library ignores the extra argument and leaves new fields unwritten: **silent** | 1 compare |
| (ii) size or magic field first in the struct | **Unsafe in principle.** `get_state` reads the first bytes of an uninitialised buffer, `set_state` reads `pos[0]` as the size. Refusal is probable, not certain | Clean status `-102`, if the caller initialised | Silent, as (i), unless the old library also checks (it does not) | 1 compare |
| (iii-a) new names, old **removed** | **Clean.** The loader stops the process and names the symbol | Same | Link error; at run time a loader stop (at load, or with lazy binding on Linux at the first versioned call) | 0 |
| (iii-b) new names, old as **status stubs** | No memory touched. **Silent wrong answer** if the client ignores the status | Same | Same as (iii-a) | 0 |
| (iii-c) new names, old as **abort stubs** | **Clean.** Our message, no memory touched, no answer returned | Same | Same as (iii-a) | 0 |
| (iv) handshake at context creation, old names kept | The old binary never calls it. Refusing "no handshake" at every struct call is a status code (as iii-b); serving the old layout instead drops the new state fields: **silent** | As remembered in the handle | Missing symbol if the handshake is a new function | 1 load and branch |

"Old names kept" is what decides (i), (ii) and (iv) against today's binary. Each becomes safe for it only when
combined with renaming, and then the renaming is the thing that protects it.

### 2.1 Alternative by alternative

**(i) Size argument.** `smrt_get_state(ctx, out, sizeof *out)`. Combined with new names it is zlib's pattern and
is sound. What it adds over names alone: it catches a hand-written binding that uses the new name with an old
struct. What it does not catch: a change of layout or meaning that keeps the size (for example a `pad` word put
to use), which the major suffix does. Filling "only that many bytes" must be rejected: a state filled partially
loses the new fields, a bank and resume then gives other results with no error. Fortran has no macro, so the
module needs a wrapper procedure passing `c_sizeof`, or every user call changes. After the break, a refusal by
size is a status code, with the weakness of (iii-b).

**(ii) Size-first struct.** `SmrtState st = SMRT_STATE_INIT;`. Every existing source must change, every element
of a particle bank must be initialised, and offsets move in all twelve structs. A 32-bit field breaks the rule
"only 8-byte members, no padding", so it must be 64-bit. Fortran: measured with gfortran 15.2 (section 7),
a `bind(C)` type with a default-initialised component arrives initialised through `intent(out)`; without the
default the library sees garbage. So every type needs a default, and no user code may bypass it.

**(iii) New names.** Protects today's binary and every later one with one rule, costs nothing per call and needs
no source change in C, C++ or Fortran. It also covers a handle passed between components built against different
headers, because the check is on each function. Weakness: one new symbol set per major, and the old ones remain
as tombstones (one line each).

* *Removed* (iii-a): measured (section 7): macOS refuses at load; Linux with `-z now` refuses at load; Linux with
  lazy binding runs `main` and every earlier call, then stops at the first missing function. It never corrupts.
  The message ("undefined symbol: smrt_open") does not say what to do.
* *Status stubs* (iii-b): a client that does not test the return value goes on. An old loop that ignores
  `smrt_fire`'s status keeps tallying the previous `SmrtStep`. Fails "never a silent wrong answer".
* *Abort stubs* (iii-c): the message says what to do, on every platform and in static links. Lazy binding is not
  a problem for today's binaries: the handle creators are tombstones, and they are the first calls a program can
  make that lead anywhere. Cost: the library ends the process (section 8).

**(iv) Handshake.** Once per context, no hot-loop argument. But `smrt_info`, `smrt_region_info`,
`smrt_node_info`, `smrt_flight_new` and both bundle calls take only a tracker, so it would have to be on the
tracker too; `tracker_into_raw` (Rust embedding) and `smrt_test_stub` make trackers without it; and a handle
remembers the layout of whoever created it, not of the code that passes the struct. Passing the version to a
renamed creator (`smrt_ctx_new_abi2(tracker, version, &ctx)`) refuses today's binary at creation, but again
only there.

### 2.2 What each alternative asks of Fortran, the tests and the version rule

| Alternative | Fortran module | Layout test | Header test | `DESIGN.md` version rule then reads |
|---|---|---|---|---|
| (i) size argument | A wrapper procedure per struct call passing `c_sizeof`, so the module stops being interfaces only | As today plus the pinned sizes of section 5 item 3 | Every struct-taking export has a size parameter; the header macro passes `sizeof` of the same argument | "A struct layout change bumps the major. The library accepts only its own `sizeof`; a layout or meaning change that keeps the size is not detected." |
| (ii) size-first struct | A default on the size component of every type; `intent(out)` stays only because of that default | New first field in twelve structs, its offset 0 and its 64-bit width | Every struct has the field and an init macro or default in both header and module | "Every public struct begins with its size. The library refuses any other value; a change that keeps the size is not detected." |
| (iii) new names | 20 `bind` names change | As today plus the pinned sizes | Section 5 item 2 | Section 4.6 |
| (iv) handshake | A new interface, and every program must call it | As today plus, if old layouts are served, the frozen layout of each | The handshake is exported and declared; every struct entry point has a refusal test without it | "A context or tracker carries the client's major. A struct call without a matching handshake returns an error." |

## 3. What existing C libraries do

zlib was read in the macOS SDK header for this task; the rest is from general knowledge, not checked here.

| Library | Mechanism | What is known to go wrong |
|---|---|---|
| zlib | `deflateInit` is a macro calling `deflateInit_(..., ZLIB_VERSION, sizeof(z_stream))`; `Z_VERSION_ERROR` | Check at creation only; bindings must pass both by hand |
| Win32 | `cbSize` first member | Forgotten initialisation; code built with a newer SDK passes a size an older system rejects (the `NOTIFYICONDATA` `_V2_SIZE` constants exist for this) |
| Vulkan | structs begin with `sType` and `pNext`: a **type tag and extension chain, not a size** | A wrong or missing `sType` is undefined behaviour, caught only by validation layers |
| Linux syscalls | size argument (`clone3`, `openat2`; `io_uring_enter` with `IORING_ENTER_EXT_ARG` takes `argsz`) or a `size` member (`perf_event_attr`); `io_uring_params` uses reserved words that must be zero, not a size | The rules for larger and smaller sizes are subtle; reserved space runs out |
| glibc | symbol versioning (`memcpy@GLIBC_2.14`); headers redirect names (`open` to `open64`) | Versioning is ELF only (we also build on macOS); binaries built on a newer glibc do not load on an older one. An unversioned 10200 reference would still need a definition to bind to, i.e. a tombstone |
| HDF5, ICU | macros map the documented name to a versioned symbol (`H5Gopen` to `H5Gopen2`; ICU appends the major) | Name lookup by `dlsym` must use the real symbol |

The recommendation is the last two rows' redirection, without ELF versioning.

## 4. The design

### 4.1 Symbols

Versioned (20): `smrt_open`, `smrt_ctx_new`, and the 18 of section 1.1. Their prototypes are today's lines of
`smrt.h`, verbatim; only the structs behind them change. The other 29 keep their names. The retired symbols are
exactly the 20 names on the left of the `#define` list in section 4.3.

`smrt_version` and `smrt_last_error_message` are never renamed.

### 4.2 Cost

Names: none. No benchmark is needed for the mechanism. `rt_capi_bench` times `smrt_fire` and `smrt_step` and
never calls `smrt_get_state` or `smrt_set_state` (checked), so the implementing task, which grows the struct,
should add a get/set round trip to it and measure the growth itself under the c3 rule.

### 4.3 Exact header text (`include/smrt.h`)

Add to the "Conventions" comment at the top:

```c
 *  - ABI. A function that takes a struct the caller allocates, and the two that create a handle
 *    (smrt_open, smrt_ctx_new), are exported as <name>_abi<major>; this header maps <name> onto it,
 *    so C and C++ sources write <name>. A program that looks symbols up itself (dlsym, ctypes) must ask
 *    for the suffixed one and check smrt_version() / 10000 == SMRT_ABI_VERSION / 10000 first. A program
 *    built against an older header ends at its first such call with a message on stderr.
```

Replace the version define and insert this block after it, before any declaration (the declarations below stay
as they are):

```c
#define SMRT_ABI_VERSION 20000 /* major*10000 + minor*100 + patch */

/* Versioned symbols: the suffix is the major version. Do not use the unsuffixed symbols. */
#define smrt_open smrt_open_abi2
#define smrt_ctx_new smrt_ctx_new_abi2
#define smrt_get_state smrt_get_state_abi2
#define smrt_set_state smrt_set_state_abi2
#define smrt_step smrt_step_abi2
#define smrt_peek smrt_peek_abi2
#define smrt_fire smrt_fire_abi2
#define smrt_locate smrt_locate_abi2
#define smrt_closest smrt_closest_abi2
#define smrt_info smrt_info_abi2
#define smrt_region_info smrt_region_info_abi2
#define smrt_node_info smrt_node_info_abi2
#define smrt_flight_new smrt_flight_new_abi2
#define smrt_flight_next smrt_flight_next_abi2
#define smrt_flight_probe smrt_flight_probe_abi2
#define smrt_flight_stop_at smrt_flight_stop_at_abi2
#define smrt_flight_get_state smrt_flight_get_state_abi2
#define smrt_flight_end smrt_flight_end_abi2
#define smrt_trace_bundle smrt_trace_bundle_abi2
#define smrt_trace_bundle_new smrt_trace_bundle_new_abi2
```

The macros are object-like, so `&smrt_step` works; `smrt.hpp` needs no change.

### 4.4 Fortran (`fortran/smrt.f90`)

`SMRT_ABI_VERSION = 20000`; in the 20 interfaces only the binding name changes, for example

```fortran
function smrt_get_state(ctx, out) bind(C, name="smrt_get_state_abi2") result(rc)
```

User sources do not change; the module must be recompiled. A stale `smrt.o` binds the old names and aborts.

### 4.5 Rust

Versioned entry points keep their Rust names (tests and the bench are unchanged) and change only the attribute:

```rust
#[unsafe(export_name = "smrt_get_state_abi2")]
pub unsafe extern "C" fn smrt_get_state(ctx: *const SmrtCtx, out: *mut SmrtState) -> i32
```

New `src/ffi/retired.rs`, one function per retired symbol:

```rust
/// A program built against the header of ABI `major` called `name`. Nothing of its arguments is
/// read (the C calling convention lets a callee ignore them), so nothing of its memory is touched.
fn retired(name: &str, major: i32) -> ! {
    // The write may fail (closed stderr); the abort does not depend on it, and nothing unwinds.
    let _ = std::panic::catch_unwind(|| {
        let _ = writeln!(
            std::io::stderr(),
            "libsmrt: {name}: this program was built against smrt.h of ABI {major}, the library is ABI {}. \
             Rebuild it against the library's smrt.h (Fortran: recompile smrt.f90).",
            SMRT_ABI_VERSION / 10000
        );
    });
    std::process::abort()
}

/// Retired symbol of ABI 1.
#[unsafe(export_name = "smrt_get_state")]
pub extern "C" fn get_state_abi1() -> ! {
    retired("smrt_get_state", 1)
}
```

Small edits that go with it: `mod retired;` in `src/ffi/mod.rs`, `use std::io::Write;` in `retired.rs`, and the
entry-point rules at the top of `src/ffi/mod.rs` and the first "Robustness" bullet of `DESIGN.md` ("Every entry point
runs inside `guard`"), which a tombstone does not follow literally: it has its own `catch_unwind` and then aborts.

### 4.6 Exact text for `DESIGN.md`

Replace the paragraph that begins "ABI version rule:" with:

> **ABI version rule.** `SMRT_ABI_VERSION` is `major*10000 + minor*100 + patch` (header, `types.rs` and
> `fortran/smrt.f90` carry the same number; `tests/it/abi.rs`, `tests/it/header.rs` and `tests/c/chords.c`
> compare them with `smrt_version()`). A new enum value or constant bumps the minor version. A change of a
> struct layout, of a signature, or of the meaning of a field bumps the major version. 10200 added
> `SMRT_NODE_UNKNOWN`; 20000 grew `SmrtState` and introduced versioned symbols.
>
> **Versioned symbols.** Every entry point that takes a pointer to a caller-allocated struct, and the handle
> creators `smrt_open` and `smrt_ctx_new`, are exported as `<name>_abi<major>`; `smrt.h` and `smrt.f90` map
> `<name>` onto it. All of them take the new suffix at every major bump, changed or not. The symbols they had
> before stay exported as tombstones (`src/ffi/retired.rs`) that read no argument, write a message to stderr and
> abort. A function outside this set whose signature or meaning changes at a major bump joins the versioned set
> at that bump, and its old name becomes a tombstone. Each major bump freezes the outgoing header as
> `tests/c/abi<old major>/smrt.h`. A program built against an older header ends there instead of having the
> library write past its buffers or return an answer it may not check. Handle creators are included so that such
> a program ends before it computes anything. `smrt_version` and `smrt_last_error_message` are never renamed.
> Nothing is checked per call.
>
> Not covered: a binding that declares the structs itself and asks for the suffixed symbol with an old layout;
> two parts of one program built against different headers that pass structs to each other; struct bytes the
> program stored (particle banks, restart files, messages between ranks) and reads back after an upgrade.

In "Layout of the crate", add `retired.rs` to the `src/ffi/` row. In "Robustness", add: "The one place the
library ends the process is a retired symbol."

## 5. Tests the implementing task must add

1. **The old binary.** A frozen verbatim copy of the 10200 `smrt.h` (`tests/c/abi1/smrt.h`, never edited) and a
   C program built against it and linked to the new library, one run per retired symbol (20): the process ends
   by `SIGABRT`, stderr names the symbol, and nothing the program prints after the call appears.
2. **The header test.** It now reads `export_name` as well as `no_mangle`. It derives the set that must be
   versioned from the signatures (any `*const` or `*mut` to a `Smrt*` struct that is not a handle, plus the two
   creators) and asserts for each: exported as `<name>_abi<SMRT_ABI_VERSION / 10000>`, mapped by a `#define` in
   `smrt.h`, bound under that name in `smrt.f90`, and a tombstone for every earlier name. The earlier names come from
   the frozen headers (`tests/c/abi1/smrt.h`, later `abi2`, ...). A new struct-taking function without a suffix
   fails, and so does an unsuffixed prototype that differs from the one in the newest frozen header.
3. **The layout test.** Today it compares Rust with the header, so changing both passes without a version bump.
   Add literal sizes and offsets of the twelve structs beside `assert_eq!(SMRT_ABI_VERSION / 10000, 2)`, so a
   layout change fails until the pin, the major and the suffixes move together.
4. **Unchanged source.** The existing C, C++ and Fortran programs and the two `sm-cli` drivers compile and pass
   with no edit (`downstream` mode).

## 6. What no mechanism here protects

* A client that never calls a versioned entry point. It owns no library struct, so there is nothing to overrun;
  it can only get handles from a Rust host, and the 29 unchanged functions remain compatible as long as their
  signatures stay (at 2.0 they do; section 4.6 versions one that changes later).
* A binding written by hand (ctypes, Julia, a private Fortran interface) that asks for `_abi2` symbols but
  declares an old struct. A size argument (i) would catch a size difference; checking `smrt_version()` is the
  binding's duty.
* Two objects of one program built against different headers: an old one allocates a `SmrtState` and a new one
  passes its pointer to the library. No size taken at the call site sees this either.
* Struct bytes the client stored and reads back after an upgrade (particle banks, restart files, MPI).
* A reader of bundle words that does not check the magic and version words.

## 7. What was measured

Small local experiments (compiler and loader behaviour only, no library code; no timing; no cloud job needed).

**Removed and abort-stub symbols**, a client built once and the library swapped under it:

```sh
cat > v1.c <<'E'
int lib_open(void){return 0;}
int lib_get(double *out){out[0]=1;return 0;}
E
cat > client.c <<'E'
#include <stdio.h>
int lib_open(void); int lib_get(double*);
int main(void){ puts("main reached"); fflush(stdout); printf("open -> %d\n", lib_open()); fflush(stdout); double s[1]; lib_get(s); puts("get done"); return 0;}
E
cat > v2a.c <<'E'
int lib_open(void){return 0;}
int lib_get_abi2(double *out){out[0]=1;return 0;}
E
cat > v2b.c <<'E'
#include <stdio.h>
#include <stdlib.h>
void lib_open(void){fputs("lib_open: built against an older header; rebuild\n",stderr);abort();}
void lib_get(void){abort();}
E
# macOS:  build = cc -shared -fPIC X.c -o libl.dylib -install_name @rpath/libl.dylib
#         link  = cc client.c -o client libl.dylib -Wl,-rpath,@executable_path
# Linux:  build = gcc -shared -fPIC X.c -o libl.so
#         link  = gcc client.c -o client libl.so -Wl,-rpath,'$ORIGIN' -Wl,-z,lazy   (then again with -Wl,-z,now)
# build v1, link, run; then build v2a over the library and run; then v2b.
```

macOS (Apple clang 21, arm64): removed symbol stops in `dyld` before `main`; the abort stub prints and aborts
at the call. Linux aarch64 (`rust:1.99` image, gcc 14.2, glibc 2.41): lazy binding reaches `main`, completes
the earlier call, then "symbol lookup error ... undefined symbol: lib_get" (exit 127); `-z now` stops before
`main`; the abort stub as on macOS. x86-64 and Windows were not run.

**Macro redirection** (C only; C++ not run). After `cc -c`, `nm` shows one symbol for the function,
`U _f_abi2`: the source spells `f`, the object references `f_abi2`.

```c
#define f f_abi2
int f(int);
int (*p)(int) = &f;
int g(void){ return f(1) + p(2); }
```

**Fortran** (one compiler: gfortran 15.2, `-std=f2008 -O2`).

```c
/* c.c */
#include <stdio.h>
#include <stdint.h>
typedef struct { uint64_t size; double x; } T;
void cget(T *out){ printf("size field seen by C = %llu\n",(unsigned long long)out->size); out->x=1; }
```

```fortran
program p
  use iso_c_binding
  implicit none
  type, bind(C) :: T
    integer(c_int64_t) :: size = 16
    real(c_double) :: x
  end type
  type, bind(C) :: U
    integer(c_int64_t) :: size
    real(c_double) :: x
  end type
  interface
    subroutine get_out(o) bind(C, name="cget")
      import :: T
      type(T), intent(out) :: o
    end subroutine
    subroutine get_out_u(o) bind(C, name="cget")
      import :: U
      type(U), intent(out) :: o
    end subroutine
  end interface
  type(T) :: a
  type(U) :: b
  a%size = 99
  call get_out(a)     ! C reads 16
  b%size = 99
  call get_out_u(b)   ! C read 6136326272 in this run (garbage)
end
```

The Rust `export_name` tombstones themselves are not compiled; test 1 of section 5 is what proves them.

## 8. Decisions for the orchestrator

1. **Abort or status for tombstones.** Abort (recommended) meets "never a silent wrong answer" whatever the
   client does, at the price of a library that ends the process, which `DESIGN.md` otherwise avoids. Status
   stubs (with `*out = NULL` from the two creators) keep the process alive and are safe for memory, but rely on
   the client testing statuses.
2. **A size argument in addition**, only if hand-written bindings are a supported client. It costs one compare
   on every struct call, including `smrt_step` and `smrt_flight_next`, and a Fortran wrapper layer. Not
   recommended now.
3. **Who implements:** `sm-rt-capi` alone for the mechanism (header, Fortran module, `types.rs`, `ffi/`, tests,
   `DESIGN.md`), in the same change as the grown state, so the interface breaks once.
