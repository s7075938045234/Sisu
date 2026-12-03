/*
 * Sisu C 解释器
 * ---------------------------------------------------------------------------
 * 单文件、不依赖外部运行时的 Sisu 语言解释器。
 * 实现中文 Sisu 方言（令/置/若/遍历/法则/接口）的词法、语法、求值与
 * 交互式 REPL。只依赖 C 标准库与 libm。
 *
 * 构建：cc -std=c11 -O2 -Wall -Wextra -o sisu sisu.c -lm
 */

#define _POSIX_C_SOURCE 200809L

#include <ctype.h>
#include <errno.h>
#include <limits.h>
#include <math.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

#ifndef PATH_MAX
#define PATH_MAX 4096
#endif

/* ========================================================================== */
/* 基础工具                                                                    */
/* ========================================================================== */

static void die_oom(void) {
    fputs("sisu: 内存不足\n", stderr);
    exit(70);
}

static void *xmalloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) die_oom();
    return p;
}

static void *xrealloc(void *p, size_t n) {
    void *q = realloc(p, n ? n : 1);
    if (!q) die_oom();
    return q;
}

static char *xstrdup(const char *s) {
    size_t n = strlen(s);
    char *p = xmalloc(n + 1);
    memcpy(p, s, n + 1);
    return p;
}

static char *xstrndup(const char *s, size_t n) {
    char *p = xmalloc(n + 1);
    memcpy(p, s, n);
    p[n] = '\0';
    return p;
}

/* ========================================================================== */
/* 值模型                                                                      */
/* ========================================================================== */

typedef enum {
    T_NIL = 0,
    T_BOOL,
    T_INT,
    T_FLOAT,
    T_STR,
    T_LIST,
    T_DICT
} Type;

typedef struct Obj Obj;
typedef struct Value Value;

struct Value {
    Type t;
    union {
        int b;
        long long i;
        double f;
        Obj *o;
    } u;
};

struct Obj {
    int rc;
    Type t;
};

typedef struct {
    Obj h;
    char *s;
    size_t len;
} Str;

typedef struct {
    Obj h;
    Value *items;
    size_t len;
    size_t cap;
} List;

typedef struct {
    char *key;
    Value val;
} Pair;

typedef struct {
    Obj h;
    Pair *pairs;
    size_t len;
    size_t cap;
} Dict;

static Value v_nil(void) {
    Value v;
    v.t = T_NIL;
    v.u.i = 0;
    return v;
}

static Value v_bool(int b) {
    Value v;
    v.t = T_BOOL;
    v.u.b = b ? 1 : 0;
    return v;
}

static Value v_int(long long i) {
    Value v;
    v.t = T_INT;
    v.u.i = i;
    return v;
}

static Value v_float(double f) {
    Value v;
    v.t = T_FLOAT;
    v.u.f = f;
    return v;
}

static Value v_str_take(char *s, size_t len) {
    Str *o = xmalloc(sizeof(Str));
    o->h.rc = 1;
    o->h.t = T_STR;
    o->s = s ? s : xstrdup("");
    o->len = len;
    Value v;
    v.t = T_STR;
    v.u.o = (Obj *)o;
    return v;
}

static Value v_str(const char *s) {
    size_t n = strlen(s);
    char *p = xmalloc(n + 1);
    memcpy(p, s, n + 1);
    return v_str_take(p, n);
}

static Value v_str_n(const char *s, size_t n) {
    char *p = xmalloc(n + 1);
    memcpy(p, s, n);
    p[n] = '\0';
    return v_str_take(p, n);
}

static Value v_list_new(void) {
    List *o = xmalloc(sizeof(List));
    o->h.rc = 1;
    o->h.t = T_LIST;
    o->items = NULL;
    o->len = 0;
    o->cap = 0;
    Value v;
    v.t = T_LIST;
    v.u.o = (Obj *)o;
    return v;
}

static Value v_dict_new(void) {
    Dict *o = xmalloc(sizeof(Dict));
    o->h.rc = 1;
    o->h.t = T_DICT;
    o->pairs = NULL;
    o->len = 0;
    o->cap = 0;
    Value v;
    v.t = T_DICT;
    v.u.o = (Obj *)o;
    return v;
}

static void val_retain(Value v) {
    if (v.t >= T_STR && v.u.o) v.u.o->rc++;
}

static void val_release(Value v);

static void list_release_items(List *l) {
    for (size_t i = 0; i < l->len; i++) val_release(l->items[i]);
    free(l->items);
}

static void dict_release_pairs(Dict *d) {
    for (size_t i = 0; i < d->len; i++) {
        free(d->pairs[i].key);
        val_release(d->pairs[i].val);
    }
    free(d->pairs);
}

static void val_release(Value v) {
    if (v.t < T_STR || !v.u.o) return;
    Obj *o = v.u.o;
    if (--o->rc > 0) return;
    switch (o->t) {
    case T_STR: {
        Str *s = (Str *)o;
        free(s->s);
        free(s);
        break;
    }
    case T_LIST: {
        List *l = (List *)o;
        list_release_items(l);
        free(l);
        break;
    }
    case T_DICT: {
        Dict *d = (Dict *)o;
        dict_release_pairs(d);
        free(d);
        break;
    }
    default:
        free(o);
        break;
    }
}

static Value val_copy(Value v) {
    val_retain(v);
    return v;
}

static void list_push(Value list, Value v) {
    if (list.t != T_LIST) {
        val_release(v);
        return;
    }
    List *l = (List *)list.u.o;
    if (l->len == l->cap) {
        l->cap = l->cap ? l->cap * 2 : 8;
        l->items = xrealloc(l->items, l->cap * sizeof(Value));
    }
    l->items[l->len++] = v;
}

static int dict_find(Value dict, const char *key, size_t *index) {
    if (dict.t != T_DICT) return 0;
    Dict *d = (Dict *)dict.u.o;
    for (size_t i = 0; i < d->len; i++) {
        if (strcmp(d->pairs[i].key, key) == 0) {
            if (index) *index = i;
            return 1;
        }
    }
    return 0;
}

static Value dict_get(Value dict, const char *key) {
    size_t i;
    if (!dict_find(dict, key, &i)) return v_nil();
    return val_copy(((Dict *)dict.u.o)->pairs[i].val);
}

static int dict_has(Value dict, const char *key) {
    return dict_find(dict, key, NULL);
}

/* 取得所有权。键会被复制。 */
static void dict_set(Value dict, const char *key, Value v) {
    if (dict.t != T_DICT) {
        val_release(v);
        return;
    }
    Dict *d = (Dict *)dict.u.o;
    size_t i;
    if (dict_find(dict, key, &i)) {
        val_release(d->pairs[i].val);
        d->pairs[i].val = v;
        return;
    }
    if (d->len == d->cap) {
        d->cap = d->cap ? d->cap * 2 : 8;
        d->pairs = xrealloc(d->pairs, d->cap * sizeof(Pair));
    }
    d->pairs[d->len].key = xstrdup(key);
    d->pairs[d->len].val = v;
    d->len++;
}

static Value val_deep_copy(Value v) {
    if (v.t == T_LIST) {
        List *l = (List *)v.u.o;
        Value out = v_list_new();
        for (size_t i = 0; i < l->len; i++)
            list_push(out, val_deep_copy(l->items[i]));
        return out;
    }
    if (v.t == T_DICT) {
        Dict *d = (Dict *)v.u.o;
        Value out = v_dict_new();
        for (size_t i = 0; i < d->len; i++)
            dict_set(out, d->pairs[i].key, val_deep_copy(d->pairs[i].val));
        return out;
    }
    return val_copy(v);
}

/* ========================================================================== */
/* 字符串缓冲                                                                  */
/* ========================================================================== */

typedef struct {
    char *s;
    size_t len;
    size_t cap;
} Buf;

static void buf_init(Buf *b) {
    b->s = NULL;
    b->len = 0;
    b->cap = 0;
}

static void buf_reserve(Buf *b, size_t add) {
    if (b->len + add + 1 <= b->cap) return;
    size_t need = b->len + add + 1;
    size_t cap = b->cap ? b->cap : 32;
    while (cap < need) {
        if (cap > (SIZE_MAX / 2)) die_oom();
        cap *= 2;
    }
    b->s = xrealloc(b->s, cap);
    b->cap = cap;
}

static void buf_put(Buf *b, const char *s, size_t n) {
    if (!n) return;
    buf_reserve(b, n);
    memcpy(b->s + b->len, s, n);
    b->len += n;
    b->s[b->len] = '\0';
}

static void buf_puts(Buf *b, const char *s) {
    buf_put(b, s, strlen(s));
}

static void buf_putc(Buf *b, char c) {
    buf_reserve(b, 1);
    b->s[b->len++] = c;
    b->s[b->len] = '\0';
}

static void buf_putf(Buf *b, const char *fmt, ...) {
    char tmp[512];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(tmp, sizeof(tmp), fmt, ap);
    va_end(ap);
    if (n < 0) return;
    if ((size_t)n < sizeof(tmp)) {
        buf_put(b, tmp, (size_t)n);
        return;
    }
    char *big = xmalloc((size_t)n + 1);
    va_start(ap, fmt);
    vsnprintf(big, (size_t)n + 1, fmt, ap);
    va_end(ap);
    buf_put(b, big, (size_t)n);
    free(big);
}

static char *buf_take(Buf *b, size_t *len) {
    if (!b->s) {
        b->s = xstrdup("");
        b->cap = 1;
    }
    char *s = b->s;
    if (len) *len = b->len;
    b->s = NULL;
    b->len = 0;
    b->cap = 0;
    return s;
}

static void buf_free(Buf *b) {
    free(b->s);
    b->s = NULL;
    b->len = 0;
    b->cap = 0;
}

/* ========================================================================== */
/* UTF-8                                                                       */
/* ========================================================================== */

/* 成功返回 1；无效序列返回 0，并按一个字节推进。 */
static int utf8_decode(const unsigned char *s, size_t n, size_t *adv,
                       unsigned *cp) {
    if (n == 0) {
        *adv = 0;
        *cp = 0;
        return 0;
    }
    unsigned c = s[0];
    if (c < 0x80) {
        *adv = 1;
        *cp = c;
        return 1;
    }
    size_t need;
    unsigned value;
    if ((c & 0xE0) == 0xC0) {
        need = 1;
        value = c & 0x1F;
        if (value < 2) {
            *adv = 1;
            *cp = 0xFFFD;
            return 0;
        }
    } else if ((c & 0xF0) == 0xE0) {
        need = 2;
        value = c & 0x0F;
    } else if ((c & 0xF8) == 0xF0) {
        need = 3;
        value = c & 0x07;
    } else {
        *adv = 1;
        *cp = 0xFFFD;
        return 0;
    }
    if (n < need + 1) {
        *adv = 1;
        *cp = 0xFFFD;
        return 0;
    }
    for (size_t i = 1; i <= need; i++) {
        if ((s[i] & 0xC0) != 0x80) {
            *adv = 1;
            *cp = 0xFFFD;
            return 0;
        }
        value = (value << 6) | (s[i] & 0x3F);
    }
    if ((need == 2 && value < 0x800) || (need == 3 && value < 0x10000) ||
        value > 0x10FFFF || (value >= 0xD800 && value <= 0xDFFF)) {
        *adv = 1;
        *cp = 0xFFFD;
        return 0;
    }
    *adv = need + 1;
    *cp = value;
    return 1;
}

static size_t utf8_count(const char *s, size_t n) {
    size_t i = 0, count = 0;
    while (i < n) {
        size_t adv = 0;
        unsigned cp = 0;
        utf8_decode((const unsigned char *)s + i, n - i, &adv, &cp);
        i += adv ? adv : 1;
        count++;
    }
    return count;
}

/* 返回第 index 个码点的字节偏移；越界返回 n。 */
static size_t utf8_offset(const char *s, size_t n, long long index) {
    if (index <= 0) return 0;
    size_t i = 0;
    long long seen = 0;
    while (i < n && seen < index) {
        size_t adv = 0;
        unsigned cp = 0;
        utf8_decode((const unsigned char *)s + i, n - i, &adv, &cp);
        i += adv ? adv : 1;
        seen++;
    }
    return i;
}

static int is_name_start_cp(unsigned cp) {
    if (cp == '_') return 1;
    if (cp < 128) return isalpha((int)cp) != 0;
    /* 乘号和除号位于拉丁扩展区，必须排除，否则会被当成标识符。 */
    if (cp == 0x00D7 || cp == 0x00F7) return 0;
    if (cp >= 0x00C0 && cp <= 0x02AF) return 1;
    if (cp >= 0x0370 && cp <= 0x052F) return 1;
    if (cp >= 0x3040 && cp <= 0x30FF) return 1;
    if (cp >= 0x3400 && cp <= 0x4DBF) return 1;
    if (cp >= 0x4E00 && cp <= 0x9FFF) return 1;
    if (cp >= 0xF900 && cp <= 0xFAFF) return 1;
    if (cp >= 0x20000 && cp <= 0x2FA1F) return 1;
    return 0;
}

static int is_name_continue_cp(unsigned cp) {
    return is_name_start_cp(cp) || (cp >= '0' && cp <= '9');
}

static int cp_is_space(unsigned cp) {
    return cp == 0x20 || cp == 0x09 || cp == 0x0A || cp == 0x0B ||
           cp == 0x0C || cp == 0x0D || cp == 0x00A0 || cp == 0x3000;
}

/* ========================================================================== */
/* 错误                                                                        */
/* ========================================================================== */

typedef struct {
    int error;
    int code;
    int line;
    int column;
    int hit_eof;
    char msg[768];
} Err;

static void err_set(Err *e, int line, int column, const char *fmt, ...) {
    if (e->error) return;
    e->error = 1;
    e->line = line;
    e->column = column;
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(e->msg, sizeof(e->msg), fmt, ap);
    va_end(ap);
}

/* ========================================================================== */
/* 环境                                                                        */
/* ========================================================================== */

typedef struct Binding {
    char *name;
    Value val;
    struct Binding *next;
} Binding;

typedef struct Env {
    struct Env *parent;
    Binding *head;
} Env;

static Env *env_new(Env *parent) {
    Env *e = xmalloc(sizeof(Env));
    e->parent = parent;
    e->head = NULL;
    return e;
}

static void env_free(Env *e) {
    if (!e) return;
    Binding *b = e->head;
    while (b) {
        Binding *next = b->next;
        free(b->name);
        val_release(b->val);
        free(b);
        b = next;
    }
    free(e);
}

/* 取得所有权。写入当前作用域：已有同名绑定则覆盖，否则新增。 */
static void env_define(Env *e, const char *name, Value v) {
    for (Binding *b = e->head; b; b = b->next) {
        if (strcmp(b->name, name) == 0) {
            val_release(b->val);
            b->val = v;
            return;
        }
    }
    Binding *b = xmalloc(sizeof(Binding));
    b->name = xstrdup(name);
    b->val = v;
    b->next = e->head;
    e->head = b;
}

/* 取得所有权。找到则替换，否则在当前层新增。 */
static int env_assign(Env *e, const char *name, Value v) {
    for (Env *cur = e; cur; cur = cur->parent) {
        for (Binding *b = cur->head; b; b = b->next) {
            if (strcmp(b->name, name) == 0) {
                val_release(b->val);
                b->val = v;
                return 1;
            }
        }
    }
    env_define(e, name, v);
    return 0;
}

/* 返回 retained 值；未找到返回 nil。 */
static Value env_get(Env *e, const char *name) {
    for (Env *cur = e; cur; cur = cur->parent) {
        for (Binding *b = cur->head; b; b = b->next) {
            if (strcmp(b->name, name) == 0) return val_copy(b->val);
        }
    }
    return v_nil();
}

/* ========================================================================== */
/* 词法                                                                        */
/* ========================================================================== */

typedef enum {
    TK_EOF = 0,
    TK_NL,
    TK_NAME,
    TK_INT,
    TK_FLOAT,
    TK_STRING,
    TK_OP
} TokKind;

typedef struct {
    TokKind kind;
    int line;
    int column;
    char *text;
    size_t tlen;
    long long ival;
    double fval;
} Token;

typedef struct {
    Token *items;
    size_t len;
    size_t cap;
} TokVec;

static void tokvec_push(TokVec *v, Token t) {
    if (v->len == v->cap) {
        v->cap = v->cap ? v->cap * 2 : 64;
        v->items = xrealloc(v->items, v->cap * sizeof(Token));
    }
    v->items[v->len++] = t;
}

static Token tok_make(TokKind kind, int line, int col) {
    Token t;
    memset(&t, 0, sizeof(t));
    t.kind = kind;
    t.line = line;
    t.column = col;
    return t;
}

static Token tok_text(TokKind kind, int line, int col, const char *s,
                      size_t n) {
    Token t = tok_make(kind, line, col);
    t.text = xstrndup(s, n);
    t.tlen = n;
    return t;
}

static int lex_source(const char *src, size_t len, TokVec *out, Err *err) {
    size_t i = 0;
    int line = 1, col = 1;

    while (i < len) {
        unsigned char c = (unsigned char)src[i];

        if (c == ' ' || c == '\t' || c == '\r' || c == '\f' || c == '\v') {
            i++;
            col++;
            continue;
        }
        if (c == '\n') {
            Token t = tok_make(TK_NL, line, col);
            tokvec_push(out, t);
            i++;
            line++;
            col = 1;
            continue;
        }
        if (c == '#') {
            while (i < len && src[i] != '\n') {
                size_t adv = 0;
                unsigned cp = 0;
                utf8_decode((const unsigned char *)src + i, len - i, &adv, &cp);
                i += adv ? adv : 1;
                col++;
            }
            continue;
        }
        if (c == '"' || c == '\'') {
            int start_line = line, start_col = col;
            char closer = (char)c;
            i++;
            col++;
            Buf b;
            buf_init(&b);
            int closed = 0;
            while (i < len) {
                unsigned char ch = (unsigned char)src[i];
                if (ch == (unsigned char)closer) {
                    i++;
                    col++;
                    closed = 1;
                    break;
                }
                if (ch == '\n') {
                    err_set(err, line, col, "字符串不能跨行");
                    buf_free(&b);
                    return 0;
                }
                if (ch == '\\') {
                    i++;
                    col++;
                    if (i >= len) {
                        err_set(err, line, col, "字符串转义不完整");
                        buf_free(&b);
                        return 0;
                    }
                    char esc = src[i];
                    char outch = 0;
                    int known = 1;
                    switch (esc) {
                    case 'n': outch = '\n'; break;
                    case 't': outch = '\t'; break;
                    case 'r': outch = '\r'; break;
                    case '\\': outch = '\\'; break;
                    case '"': outch = '"'; break;
                    case '\'': outch = '\''; break;
                    case '0': outch = '\0'; break;
                    default: known = 0; break;
                    }
                    if (known == 1) {
                        buf_putc(&b, outch);
                        i++;
                        col++;
                    } else if (known == 2) {
                        i += strlen("”");
                        col++;
                    } else {
                        err_set(err, line, col, "未知转义 \\%c", esc);
                        buf_free(&b);
                        return 0;
                    }
                    continue;
                }
                size_t adv = 0;
                unsigned cp = 0;
                utf8_decode((const unsigned char *)src + i, len - i, &adv, &cp);
                if (!adv) adv = 1;
                buf_put(&b, src + i, adv);
                i += adv;
                col++;
            }
            if (!closed) {
                err_set(err, start_line, start_col, "字符串没有结束");
                buf_free(&b);
                return 0;
            }
            size_t slen = 0;
            char *s = buf_take(&b, &slen);
            Token t = tok_make(TK_STRING, start_line, start_col);
            t.text = s;
            t.tlen = slen;
            tokvec_push(out, t);
            continue;
        }
        if (c == 0xE2 && i + 2 < len && (unsigned char)src[i + 1] == 0x80 &&
            (unsigned char)src[i + 2] == 0x9C) {
            /* U+201C “ */
            int start_line = line, start_col = col;
            i += 3;
            col++;
            Buf b;
            buf_init(&b);
            int closed = 0;
            while (i < len) {
                if (i + 2 < len && (unsigned char)src[i] == 0xE2 &&
                    (unsigned char)src[i + 1] == 0x80 &&
                    (unsigned char)src[i + 2] == 0x9D) {
                    i += 3;
                    col++;
                    closed = 1;
                    break;
                }
                if (src[i] == '\n') {
                    err_set(err, line, col, "字符串不能跨行");
                    buf_free(&b);
                    return 0;
                }
                if (src[i] == '\\') {
                    i++;
                    col++;
                    if (i >= len) {
                        err_set(err, line, col, "字符串转义不完整");
                        buf_free(&b);
                        return 0;
                    }
                    char esc = src[i];
                    char outch = 0;
                    int known = 1;
                    switch (esc) {
                    case 'n': outch = '\n'; break;
                    case 't': outch = '\t'; break;
                    case 'r': outch = '\r'; break;
                    case '\\': outch = '\\'; break;
                    case '"': outch = '"'; break;
                    case '\'': outch = '\''; break;
                    case '0': outch = '\0'; break;
                    default: known = 0; break;
                    }
                    if (known == 1) {
                        buf_putc(&b, outch);
                        i++;
                        col++;
                    } else {
                        err_set(err, line, col, "未知转义 \\%c", esc);
                        buf_free(&b);
                        return 0;
                    }
                    continue;
                }
                size_t adv = 0;
                unsigned cp = 0;
                utf8_decode((const unsigned char *)src + i, len - i, &adv, &cp);
                if (!adv) adv = 1;
                buf_put(&b, src + i, adv);
                i += adv;
                col++;
            }
            if (!closed) {
                err_set(err, start_line, start_col, "字符串没有结束");
                buf_free(&b);
                return 0;
            }
            size_t slen = 0;
            char *s = buf_take(&b, &slen);
            Token t = tok_make(TK_STRING, start_line, start_col);
            t.text = s;
            t.tlen = slen;
            tokvec_push(out, t);
            continue;
        }
        if (c >= '0' && c <= '9') {
            int start_line = line, start_col = col;
            size_t start = i;
            while (i < len && src[i] >= '0' && src[i] <= '9') {
                i++;
                col++;
            }
            int is_float = 0;
            if (i + 1 < len && src[i] == '.' && src[i + 1] >= '0' &&
                src[i + 1] <= '9') {
                is_float = 1;
                i++;
                col++;
                while (i < len && src[i] >= '0' && src[i] <= '9') {
                    i++;
                    col++;
                }
            }
            char *text = xstrndup(src + start, i - start);
            Token t = tok_make(is_float ? TK_FLOAT : TK_INT, start_line,
                               start_col);
            t.text = text;
            t.tlen = i - start;
            if (is_float) {
                t.fval = strtod(text, NULL);
            } else {
                errno = 0;
                t.ival = strtoll(text, NULL, 10);
                if (errno == ERANGE) t.ival = LLONG_MAX;
            }
            tokvec_push(out, t);
            continue;
        }

        size_t adv = 0;
        unsigned cp = 0;
        int valid = utf8_decode((const unsigned char *)src + i, len - i, &adv,
                                &cp);
        if (!valid) {
            err_set(err, line, col, "无法识别的 UTF-8 字节");
            return 0;
        }
        if (is_name_start_cp(cp)) {
            int start_line = line, start_col = col;
            size_t start = i;
            while (i < len) {
                size_t a2 = 0;
                unsigned c2 = 0;
                if (!utf8_decode((const unsigned char *)src + i, len - i, &a2,
                                 &c2))
                    break;
                if (!is_name_continue_cp(c2)) break;
                i += a2;
                col++;
            }
            Token t = tok_text(TK_NAME, start_line, start_col, src + start,
                               i - start);
            tokvec_push(out, t);
            continue;
        }

        /* 双字符运算符 */
        if (i + 1 < len) {
            char two[3] = {src[i], src[i + 1], 0};
            if (!strcmp(two, "<=") || !strcmp(two, ">=") ||
                !strcmp(two, "!=") || !strcmp(two, "==") ||
                !strcmp(two, "&&") || !strcmp(two, "||") ||
                !strcmp(two, "//") || !strcmp(two, "<>")) {
                Token t = tok_text(TK_OP, line, col, two, 2);
                tokvec_push(out, t);
                i += 2;
                col += 2;
                continue;
            }
        }

        int matched = 1;
        char opbuf[8] = {0};
        if (cp < 128) {
            if (strchr("+-*/%=<>!(),;:.{}[]&|", (int)cp)) {
                opbuf[0] = (char)cp;
            } else {
                matched = 0;
            }
        } else {
            switch (cp) {
            case 0x2254: strcpy(opbuf, "≔"); break;     /* ≔ */
            case 0x27E8: strcpy(opbuf, "⟨"); break;     /* ⟨ */
            case 0x27E9: strcpy(opbuf, "⟩"); break;     /* ⟩ */
            case 0x2264: strcpy(opbuf, "≤"); break;     /* ≤ */
            case 0x2265: strcpy(opbuf, "≥"); break;     /* ≥ */
            case 0x2260: strcpy(opbuf, "≠"); break;     /* ≠ */
            case 0x21D2: strcpy(opbuf, "⇒"); break;     /* ⇒ */
            case 0x00D7: strcpy(opbuf, "×"); break;     /* × */
            case 0x00F7: strcpy(opbuf, "÷"); break;     /* ÷ */
            case 0x2212: strcpy(opbuf, "−"); break;     /* − */
            case 0xFF0C: strcpy(opbuf, ","); break;     /* ， */
            case 0xFF1B: strcpy(opbuf, ";"); break;     /* ； */
            case 0xFF1A: strcpy(opbuf, ":"); break;     /* ： */
            case 0x3001: strcpy(opbuf, ","); break;     /* 、 */
            case 0xFF08: strcpy(opbuf, "("); break;     /* （ */
            case 0xFF09: strcpy(opbuf, ")"); break;     /* ） */
            case 0x3010: strcpy(opbuf, "["); break;     /* 【 */
            case 0x3011: strcpy(opbuf, "]"); break;     /* 】 */
            case 0xFF0B: strcpy(opbuf, "+"); break;     /* ＋ */
            case 0xFF0D: strcpy(opbuf, "-"); break;     /* － */
            case 0xFF0A: strcpy(opbuf, "*"); break;     /* ＊ */
            case 0xFF0F: strcpy(opbuf, "/"); break;     /* ／ */
            case 0xFF1D: strcpy(opbuf, "="); break;     /* ＝ */
            case 0xFF1C: strcpy(opbuf, "<"); break;     /* ＜ */
            case 0xFF1E: strcpy(opbuf, ">"); break;     /* ＞ */
            case 0xFF05: strcpy(opbuf, "%"); break;     /* ％ */
            case 0xFF01: strcpy(opbuf, "!"); break;     /* ！ */
            case 0xFF06: strcpy(opbuf, "&"); break;     /* ＆ */
            case 0xFF5C: strcpy(opbuf, "|"); break;     /* ｜ */
            case 0xFF3B: strcpy(opbuf, "["); break;     /* ［ */
            case 0xFF3D: strcpy(opbuf, "]"); break;     /* ］ */
            case 0xFF5B: strcpy(opbuf, "{"); break;     /* ｛ */
            case 0xFF5D: strcpy(opbuf, "}"); break;     /* ｝ */
            default: matched = 0; break;
            }
        }
        if (!matched) {
            err_set(err, line, col, "无法识别的字符 U+%04X", cp);
            return 0;
        }
        Token t = tok_text(TK_OP, line, col, opbuf, strlen(opbuf));
        tokvec_push(out, t);
        i += adv;
        col++;
    }

    Token eof = tok_make(TK_EOF, line, col);
    tokvec_push(out, eof);
    return 1;
}

static void tokvec_free(TokVec *v) {
    for (size_t i = 0; i < v->len; i++) free(v->items[i].text);
    free(v->items);
    v->items = NULL;
    v->len = v->cap = 0;
}

/* ========================================================================== */
/* 抽象语法树                                                                  */
/* ========================================================================== */

typedef struct Expr Expr;
typedef struct Stmt Stmt;

typedef enum {
    E_LITERAL,
    E_VAR,
    E_LIST,
    E_DICT,
    E_UNARY,
    E_BINARY,
    E_CALL,
    E_MEMBER,
    E_INDEX
} ExprKind;

typedef enum {
    U_NEG,
    U_NOT
} UnaryOp;

typedef enum {
    B_ADD,
    B_SUB,
    B_MUL,
    B_DIV,
    B_MOD,
    B_EQ,
    B_NE,
    B_LT,
    B_GT,
    B_LE,
    B_GE,
    B_IN,
    B_CONTAINS,
    B_AND,
    B_OR
} BinaryOp;

typedef struct {
    char *key;
    Expr *value;
} DictEntry;

struct Expr {
    ExprKind kind;
    int line;
    union {
        struct {
            Type t;
            long long i;
            double f;
            int b;
            char *s;
            size_t slen;
        } lit;
        char *var;
        struct {
            Expr **items;
            size_t len;
        } list;
        struct {
            DictEntry *entries;
            size_t len;
        } dict;
        struct {
            UnaryOp op;
            Expr *a;
        } unary;
        struct {
            BinaryOp op;
            Expr *a;
            Expr *b;
        } binary;
        struct {
            char *name;
            Expr **args;
            size_t len;
        } call;
        struct {
            Expr *target;
            char *name;
        } member;
        struct {
            Expr *target;
            Expr *index;
        } index;
    } as;
};

typedef enum {
    S_LING,
    S_RETURN,
    S_IF,
    S_FOR,
    S_BREAK,
    S_CONTINUE,
    S_THROW,
    S_REQUIRE,
    S_EXPR
} StmtKind;

typedef struct {
    Expr *cond;
    Stmt **body;
    size_t nbody;
} Branch;

struct Stmt {
    StmtKind kind;
    int line;
    union {
        struct {
            char *name;
            Expr *expr;
            int assign; /* 1 = 置 */
        } ling;
        struct {
            Expr *expr;
        } ret;
        struct {
            Branch *branches;
            size_t nbranches;
            Stmt **otherwise;
            size_t notherwise;
        } iff;
        struct {
            char *names[2];
            int nnames;
            Expr *source;
            Stmt **body;
            size_t nbody;
        } loop;
        struct {
            Expr *expr;
        } throw_;
        struct {
            Expr *expr;
            Expr *msg;
        } require_;
        struct {
            Expr *expr;
        } expr;
    } as;
};

typedef enum {
    U_FUNCTION,
    U_INTERFACE
} UnitKind;

typedef struct {
    char *name;
    char **params;
    size_t nparams;
    Stmt **body;
    size_t nbody;
    UnitKind kind;
    int line;
} Unit;

typedef struct {
    Unit **units;
    size_t nunits;
    Stmt **top;
    size_t ntop;
} Program;

static Expr *expr_new(ExprKind kind, int line) {
    Expr *e = xmalloc(sizeof(Expr));
    memset(e, 0, sizeof(*e));
    e->kind = kind;
    e->line = line;
    return e;
}

static Stmt *stmt_new(StmtKind kind, int line) {
    Stmt *s = xmalloc(sizeof(Stmt));
    memset(s, 0, sizeof(*s));
    s->kind = kind;
    s->line = line;
    return s;
}

static void expr_list_push(Expr ***arr, size_t *len, Expr *e) {
    *arr = xrealloc(*arr, (*len + 1) * sizeof(Expr *));
    (*arr)[(*len)++] = e;
}

static void stmt_list_push(Stmt ***arr, size_t *len, Stmt *s) {
    *arr = xrealloc(*arr, (*len + 1) * sizeof(Stmt *));
    (*arr)[(*len)++] = s;
}

/* ========================================================================== */
/* 语法分析                                                                    */
/* ========================================================================== */

typedef struct {
    Token *toks;
    size_t ntoks;
    size_t pos;
    Err *err;
    int hit_eof;
} Parser;

static Token *cur(Parser *p) {
    return &p->toks[p->pos];
}

static Token *peek(Parser *p, size_t off) {
    size_t i = p->pos + off;
    if (i >= p->ntoks) i = p->ntoks - 1;
    return &p->toks[i];
}

static int check_op(Parser *p, const char *op) {
    Token *t = cur(p);
    return t->kind == TK_OP && strcmp(t->text, op) == 0;
}

static int check_name(Parser *p, const char *name) {
    Token *t = cur(p);
    return t->kind == TK_NAME && strcmp(t->text, name) == 0;
}

static int accept_op(Parser *p, const char *op) {
    if (!check_op(p, op)) return 0;
    p->pos++;
    return 1;
}

static int accept_name(Parser *p, const char *name) {
    if (!check_name(p, name)) return 0;
    p->pos++;
    return 1;
}

static void parse_error(Parser *p, const char *fmt, ...) {
    if (p->err->error) return;
    Token *t = cur(p);
    if (t->kind == TK_EOF) p->hit_eof = 1;
    p->err->error = 1;
    p->err->line = t->line;
    p->err->column = t->column;
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(p->err->msg, sizeof(p->err->msg), fmt, ap);
    va_end(ap);
}

static void skip_nl(Parser *p) {
    while (cur(p)->kind == TK_NL) p->pos++;
}

static int expect_op(Parser *p, const char *op, const char *what) {
    if (accept_op(p, op)) return 1;
    Token *t = cur(p);
    if (t->kind == TK_EOF)
        parse_error(p, "缺少%s，输入提前结束", what ? what : op);
    else
        parse_error(p, "缺少%s，实际得到 %s", what ? what : op,
                    t->kind == TK_NAME || t->kind == TK_OP ? t->text : "该记号");
    return 0;
}

static char *expect_name(Parser *p, const char *what) {
    Token *t = cur(p);
    if (t->kind != TK_NAME) {
        parse_error(p, "期望%s，实际得到 %s", what,
                    t->kind == TK_EOF ? "输入结束" : t->text);
        return NULL;
    }
    p->pos++;
    return xstrndup(t->text, t->tlen);
}

static Expr *parse_expr(Parser *p);
static Stmt *parse_stmt(Parser *p);
static Stmt **parse_block(Parser *p, size_t *count, const char **stops,
                          size_t nstops);

static Expr *parse_primary(Parser *p) {
    Token *t = cur(p);
    if (t->kind == TK_INT) {
        p->pos++;
        Expr *e = expr_new(E_LITERAL, t->line);
        e->as.lit.t = T_INT;
        e->as.lit.i = t->ival;
        return e;
    }
    if (t->kind == TK_FLOAT) {
        p->pos++;
        Expr *e = expr_new(E_LITERAL, t->line);
        e->as.lit.t = T_FLOAT;
        e->as.lit.f = t->fval;
        return e;
    }
    if (t->kind == TK_STRING) {
        p->pos++;
        Expr *e = expr_new(E_LITERAL, t->line);
        e->as.lit.t = T_STR;
        e->as.lit.s = xstrndup(t->text, t->tlen);
        e->as.lit.slen = t->tlen;
        return e;
    }
    if (t->kind == TK_NAME) {
        if (!strcmp(t->text, "真") || !strcmp(t->text, "tosi") ||
            !strcmp(t->text, "true")) {
            p->pos++;
            Expr *e = expr_new(E_LITERAL, t->line);
            e->as.lit.t = T_BOOL;
            e->as.lit.b = 1;
            return e;
        }
        if (!strcmp(t->text, "假") || !strcmp(t->text, "epätosi") ||
            !strcmp(t->text, "false")) {
            p->pos++;
            Expr *e = expr_new(E_LITERAL, t->line);
            e->as.lit.t = T_BOOL;
            e->as.lit.b = 0;
            return e;
        }
        if (!strcmp(t->text, "空") || !strcmp(t->text, "tyhjä") ||
            !strcmp(t->text, "null") || !strcmp(t->text, "nil")) {
            p->pos++;
            Expr *e = expr_new(E_LITERAL, t->line);
            e->as.lit.t = T_NIL;
            return e;
        }
        p->pos++;
        Expr *e = expr_new(E_VAR, t->line);
        e->as.var = xstrndup(t->text, t->tlen);
        return e;
    }
    if (t->kind == TK_OP && !strcmp(t->text, "[")) {
        p->pos++;
        Expr *e = expr_new(E_LIST, t->line);
        skip_nl(p);
        while (!check_op(p, "]")) {
            if (cur(p)->kind == TK_EOF) {
                parse_error(p, "列表没有闭合");
                return e;
            }
            Expr *item = parse_expr(p);
            if (!item) return e;
            expr_list_push(&e->as.list.items, &e->as.list.len, item);
            skip_nl(p);
            if (accept_op(p, ";") || accept_op(p, ",")) {
                skip_nl(p);
                continue;
            }
            if (!check_op(p, "]")) {
                parse_error(p, "数组元素之间需要逗号或分号");
                return e;
            }
        }
        p->pos++;
        return e;
    }
    if (t->kind == TK_OP && !strcmp(t->text, "{")) {
        p->pos++;
        Expr *e = expr_new(E_DICT, t->line);
        skip_nl(p);
        while (!check_op(p, "}")) {
            Token *kt = cur(p);
            char *key = NULL;
            if (kt->kind == TK_STRING || kt->kind == TK_NAME) {
                key = xstrndup(kt->text, kt->tlen);
                p->pos++;
            } else {
                parse_error(p, "对象键必须是文本或名称");
                return e;
            }
            if (!expect_op(p, ":", "冒号")) {
                free(key);
                return e;
            }
            Expr *value = parse_expr(p);
            if (!value) {
                free(key);
                return e;
            }
            e->as.dict.entries =
                xrealloc(e->as.dict.entries,
                         (e->as.dict.len + 1) * sizeof(DictEntry));
            e->as.dict.entries[e->as.dict.len].key = key;
            e->as.dict.entries[e->as.dict.len].value = value;
            e->as.dict.len++;
            skip_nl(p);
            if (accept_op(p, ";") || accept_op(p, ",")) {
                skip_nl(p);
                continue;
            }
            if (!check_op(p, "}")) {
                parse_error(p, "对象成员之间需要逗号或分号");
                return e;
            }
        }
        p->pos++;
        return e;
    }
    if (t->kind == TK_OP && !strcmp(t->text, "(")) {
        p->pos++;
        Expr *inner = parse_expr(p);
        if (!inner) return NULL;
        if (!expect_op(p, ")", "右括号")) return inner;
        return inner;
    }
    parse_error(p, "无法组成表达式：%s",
                t->kind == TK_EOF ? "输入结束" : t->text);
    return NULL;
}

static Expr *parse_postfix(Parser *p) {
    Expr *e = parse_primary(p);
    if (!e) return NULL;
    for (;;) {
        if (check_op(p, ".") && peek(p, 1)->kind == TK_NAME) {
            p->pos++;
            char *name = expect_name(p, "成员名称");
            if (!name) return e;
            Expr *m = expr_new(E_MEMBER, e->line);
            m->as.member.target = e;
            m->as.member.name = name;
            e = m;
            continue;
        }
        if (accept_op(p, "[")) {
            Expr *idx = parse_expr(p);
            if (!idx) return e;
            if (!expect_op(p, "]", "右方括号")) return e;
            Expr *ix = expr_new(E_INDEX, e->line);
            ix->as.index.target = e;
            ix->as.index.index = idx;
            e = ix;
            continue;
        }
        if (check_op(p, "⟨") || check_op(p, "(")) {
            int angle = check_op(p, "⟨");
            const char *close = angle ? "⟩" : ")";
            p->pos++;
            if (e->kind != E_VAR) {
                parse_error(p, "只能调用具名函数");
                return e;
            }
            Expr *call = expr_new(E_CALL, e->line);
            call->as.call.name = xstrdup(e->as.var);
            skip_nl(p);
            while (!check_op(p, close)) {
                if (cur(p)->kind == TK_EOF) {
                    parse_error(p, "调用参数没有闭合");
                    return call;
                }
                Expr *arg = parse_expr(p);
                if (!arg) return call;
                expr_list_push(&call->as.call.args, &call->as.call.len, arg);
                skip_nl(p);
                if (accept_op(p, ";") || accept_op(p, ",")) {
                    skip_nl(p);
                    continue;
                }
                if (!check_op(p, close)) {
                    parse_error(p, "参数之间需要分号或逗号");
                    return call;
                }
            }
            p->pos++;
            e = call;
            continue;
        }
        break;
    }
    return e;
}

static Expr *parse_unary(Parser *p) {
    if (check_name(p, "非") || check_name(p, "ei") ||
        check_name(p, "not") || check_op(p, "!")) {
        int line = cur(p)->line;
        p->pos++;
        Expr *a = parse_unary(p);
        if (!a) return NULL;
        Expr *e = expr_new(E_UNARY, line);
        e->as.unary.op = U_NOT;
        e->as.unary.a = a;
        return e;
    }
    if (check_op(p, "-") || check_op(p, "−")) {
        int line = cur(p)->line;
        p->pos++;
        Expr *a = parse_unary(p);
        if (!a) return NULL;
        Expr *e = expr_new(E_UNARY, line);
        e->as.unary.op = U_NEG;
        e->as.unary.a = a;
        return e;
    }
    return parse_postfix(p);
}

static Expr *parse_mul(Parser *p) {
    Expr *left = parse_unary(p);
    if (!left) return NULL;
    while (check_op(p, "*") || check_op(p, "×") || check_op(p, "/") ||
           check_op(p, "÷") || check_op(p, "%")) {
        Token *op = cur(p);
        p->pos++;
        Expr *right = parse_unary(p);
        if (!right) return left;
        Expr *e = expr_new(E_BINARY, op->line);
        if (!strcmp(op->text, "*") || !strcmp(op->text, "×"))
            e->as.binary.op = B_MUL;
        else if (!strcmp(op->text, "/") || !strcmp(op->text, "÷"))
            e->as.binary.op = B_DIV;
        else
            e->as.binary.op = B_MOD;
        e->as.binary.a = left;
        e->as.binary.b = right;
        left = e;
    }
    return left;
}

static Expr *parse_add(Parser *p) {
    Expr *left = parse_mul(p);
    if (!left) return NULL;
    while (check_op(p, "+") || check_op(p, "-") || check_op(p, "−")) {
        Token *op = cur(p);
        p->pos++;
        Expr *right = parse_mul(p);
        if (!right) return left;
        Expr *e = expr_new(E_BINARY, op->line);
        e->as.binary.op = !strcmp(op->text, "+") ? B_ADD : B_SUB;
        e->as.binary.a = left;
        e->as.binary.b = right;
        left = e;
    }
    return left;
}

static Expr *parse_cmp(Parser *p) {
    Expr *left = parse_add(p);
    if (!left) return NULL;
    for (;;) {
        BinaryOp op;
        Token *t = cur(p);
        if (t->kind == TK_OP) {
            if (!strcmp(t->text, "=") || !strcmp(t->text, "=="))
                op = B_EQ;
            else if (!strcmp(t->text, "≠") || !strcmp(t->text, "!=") ||
                     !strcmp(t->text, "<>"))
                op = B_NE;
            else if (!strcmp(t->text, "<"))
                op = B_LT;
            else if (!strcmp(t->text, ">"))
                op = B_GT;
            else if (!strcmp(t->text, "≤") || !strcmp(t->text, "<="))
                op = B_LE;
            else if (!strcmp(t->text, "≥") || !strcmp(t->text, ">="))
                op = B_GE;
            else
                break;
        } else if (t->kind == TK_NAME && !strcmp(t->text, "包含")) {
            op = B_CONTAINS;
        } else if (t->kind == TK_NAME && !strcmp(t->text, "in")) {
            op = B_IN;
        } else {
            break;
        }
        p->pos++;
        Expr *right = parse_add(p);
        if (!right) return left;
        Expr *e = expr_new(E_BINARY, t->line);
        e->as.binary.op = op;
        e->as.binary.a = left;
        e->as.binary.b = right;
        left = e;
    }
    return left;
}

static Expr *parse_and(Parser *p) {
    Expr *left = parse_cmp(p);
    if (!left) return NULL;
    while (check_name(p, "且") || check_name(p, "ja") || check_op(p, "&&")) {
        Token *op = cur(p);
        p->pos++;
        Expr *right = parse_cmp(p);
        if (!right) return left;
        Expr *e = expr_new(E_BINARY, op->line);
        e->as.binary.op = B_AND;
        e->as.binary.a = left;
        e->as.binary.b = right;
        left = e;
    }
    return left;
}

static Expr *parse_expr(Parser *p) {
    Expr *left = parse_and(p);
    if (!left) return NULL;
    while (check_name(p, "或") || check_name(p, "tai") || check_op(p, "||")) {
        Token *op = cur(p);
        p->pos++;
        Expr *right = parse_and(p);
        if (!right) return left;
        Expr *e = expr_new(E_BINARY, op->line);
        e->as.binary.op = B_OR;
        e->as.binary.a = left;
        e->as.binary.b = right;
        left = e;
    }
    return left;
}

static int is_stop(Parser *p, const char **stops, size_t nstops) {
    if (cur(p)->kind != TK_NAME) return 0;
    for (size_t i = 0; i < nstops; i++)
        if (!strcmp(cur(p)->text, stops[i])) return 1;
    return 0;
}

static Stmt **parse_block(Parser *p, size_t *count, const char **stops,
                          size_t nstops) {
    Stmt **body = NULL;
    size_t len = 0;
    *count = 0;
    for (;;) {
        skip_nl(p);
        if (cur(p)->kind == TK_EOF) {
            parse_error(p, "语句块没有结束");
            *count = len;
            return body;
        }
        if (check_op(p, ".")) {
            *count = len;
            return body;
        }
        if (is_stop(p, stops, nstops)) {
            *count = len;
            return body;
        }
        Stmt *s = parse_stmt(p);
        if (!s || p->err->error) {
            *count = len;
            return body;
        }
        stmt_list_push(&body, &len, s);
        if (cur(p)->kind == TK_NL) {
            skip_nl(p);
            continue;
        }
        if (accept_op(p, ";")) continue;
        if (check_op(p, ".") || is_stop(p, stops, nstops) ||
            cur(p)->kind == TK_EOF)
            continue;
        parse_error(p, "语句之后缺少换行或分号");
        *count = len;
        return body;
    }
}

static Stmt *parse_if(Parser *p) {
    int line = cur(p)->line;
    p->pos++;
    Expr *cond = parse_expr(p);
    if (!cond) return NULL;
    skip_nl(p);
    const char *stops[] = {"否则若", "否则", "muuten", "muutoin"};
    Stmt *s = stmt_new(S_IF, line);
    s->as.iff.branches = xmalloc(sizeof(Branch));
    s->as.iff.nbranches = 1;
    s->as.iff.branches[0].cond = cond;
    s->as.iff.branches[0].body =
        parse_block(p, &s->as.iff.branches[0].nbody, stops, 4);

    while (check_name(p, "否则若")) {
        p->pos++;
        Expr *c = parse_expr(p);
        if (!c) return s;
        skip_nl(p);
        s->as.iff.branches =
            xrealloc(s->as.iff.branches,
                     (s->as.iff.nbranches + 1) * sizeof(Branch));
        Branch *b = &s->as.iff.branches[s->as.iff.nbranches++];
        b->cond = c;
        b->body = parse_block(p, &b->nbody, stops, 4);
    }
    if (check_name(p, "否则") || check_name(p, "muuten") ||
        check_name(p, "muutoin")) {
        p->pos++;
        skip_nl(p);
        s->as.iff.otherwise = parse_block(p, &s->as.iff.notherwise, NULL, 0);
    }
    if (!expect_op(p, ".", "条件语句结束点号")) return s;
    return s;
}

static Stmt *parse_for(Parser *p) {
    int line = cur(p)->line;
    p->pos++;
    Stmt *s = stmt_new(S_FOR, line);
    char *n1 = expect_name(p, "遍历变量名");
    if (!n1) return s;
    s->as.loop.names[0] = n1;
    s->as.loop.nnames = 1;
    if (accept_op(p, ",")) {
        char *n2 = expect_name(p, "第二个遍历变量名");
        if (!n2) return s;
        s->as.loop.names[1] = n2;
        s->as.loop.nnames = 2;
    }
    if (!accept_name(p, "于")) {
        parse_error(p, "遍历需要“于”");
        return s;
    }
    Expr *src = parse_expr(p);
    if (!src) return s;
    s->as.loop.source = src;
    skip_nl(p);
    s->as.loop.body = parse_block(p, &s->as.loop.nbody, NULL, 0);
    if (!expect_op(p, ".", "遍历结束点号")) return s;
    return s;
}

static Stmt *parse_stmt(Parser *p) {
    Token *t = cur(p);
    if (t->kind == TK_NAME) {
        if (!strcmp(t->text, "令") || !strcmp(t->text, "arvo")) {
            p->pos++;
            Stmt *s = stmt_new(S_LING, t->line);
            s->as.ling.name = expect_name(p, "变量名");
            if (!s->as.ling.name) return s;
            if (!expect_op(p, "≔", "≔")) return s;
            s->as.ling.expr = parse_expr(p);
            s->as.ling.assign = 0;
            return s;
        }
        if (!strcmp(t->text, "置")) {
            p->pos++;
            Stmt *s = stmt_new(S_LING, t->line);
            s->as.ling.name = expect_name(p, "变量名");
            if (!s->as.ling.name) return s;
            if (!expect_op(p, "≔", "≔")) return s;
            s->as.ling.expr = parse_expr(p);
            s->as.ling.assign = 1;
            return s;
        }
        if (!strcmp(t->text, "返回") || !strcmp(t->text, "luovuta") ||
            !strcmp(t->text, "päätä") || !strcmp(t->text, "palauta")) {
            p->pos++;
            Stmt *s = stmt_new(S_RETURN, t->line);
            if (cur(p)->kind == TK_NL || check_op(p, ".") ||
                check_op(p, ";") || cur(p)->kind == TK_EOF)
                return s;
            s->as.ret.expr = parse_expr(p);
            return s;
        }
        if (!strcmp(t->text, "若") || !strcmp(t->text, "jos"))
            return parse_if(p);
        if (!strcmp(t->text, "遍历") || !strcmp(t->text, "jokainen") ||
            !strcmp(t->text, "for"))
            return parse_for(p);
        if (!strcmp(t->text, "跳出") || !strcmp(t->text, "break")) {
            p->pos++;
            return stmt_new(S_BREAK, t->line);
        }
        if (!strcmp(t->text, "继续") || !strcmp(t->text, "continue")) {
            p->pos++;
            return stmt_new(S_CONTINUE, t->line);
        }
        if (!strcmp(t->text, "抛出") || !strcmp(t->text, "throw")) {
            p->pos++;
            Stmt *s = stmt_new(S_THROW, t->line);
            s->as.throw_.expr = parse_expr(p);
            return s;
        }
        if (!strcmp(t->text, "vaadi") || !strcmp(t->text, "varmista")) {
            p->pos++;
            Stmt *s = stmt_new(S_REQUIRE, t->line);
            s->as.require_.expr = parse_expr(p);
            if (accept_op(p, ","))
                s->as.require_.msg = parse_expr(p);
            return s;
        }
    }
    Stmt *s = stmt_new(S_EXPR, t->line);
    s->as.expr.expr = parse_expr(p);
    return s;
}

static int is_unit_keyword(Token *t) {
    if (t->kind != TK_NAME) return 0;
    return !strcmp(t->text, "接口") || !strcmp(t->text, "vaikutus") ||
           !strcmp(t->text, "palvelu") || !strcmp(t->text, "法则") ||
           !strcmp(t->text, "johdos") || !strcmp(t->text, "kehitys") ||
           !strcmp(t->text, "funktio");
}

static Unit *parse_unit(Parser *p) {
    Token *kw = cur(p);
    UnitKind kind = U_FUNCTION;
    if (!strcmp(kw->text, "接口") || !strcmp(kw->text, "vaikutus") ||
        !strcmp(kw->text, "palvelu"))
        kind = U_INTERFACE;
    p->pos++;
    Unit *u = xmalloc(sizeof(Unit));
    memset(u, 0, sizeof(*u));
    u->kind = kind;
    u->line = kw->line;
    u->name = expect_name(p, "单元名称");
    if (!u->name) return u;
    if (accept_op(p, "⟨")) {
        skip_nl(p);
        while (!check_op(p, "⟩")) {
            char *name = expect_name(p, "参数名");
            if (!name) return u;
            u->params = xrealloc(u->params,
                                 (u->nparams + 1) * sizeof(char *));
            u->params[u->nparams++] = name;
            skip_nl(p);
            if (accept_op(p, ";") || accept_op(p, ",")) {
                skip_nl(p);
                continue;
            }
            if (!check_op(p, "⟩")) {
                parse_error(p, "参数之间需要分号或逗号");
                return u;
            }
        }
        p->pos++;
    }
    skip_nl(p);
    u->body = parse_block(p, &u->nbody, NULL, 0);
    if (!expect_op(p, ".", "单元结束点号")) return u;
    return u;
}

static Program *parse_program(const char *src, size_t len, Err *err) {
    TokVec tv = {0};
    if (!lex_source(src, len, &tv, err)) {
        tokvec_free(&tv);
        return NULL;
    }
    Parser p;
    p.toks = tv.items;
    p.ntoks = tv.len;
    p.pos = 0;
    p.err = err;
    p.hit_eof = 0;

    Program *prog = xmalloc(sizeof(Program));
    memset(prog, 0, sizeof(*prog));

    skip_nl(&p);
    while (cur(&p)->kind != TK_EOF) {
        if (is_unit_keyword(cur(&p))) {
            Unit *u = parse_unit(&p);
            if (err->error) break;
            prog->units = xrealloc(prog->units,
                                   (prog->nunits + 1) * sizeof(Unit *));
            prog->units[prog->nunits++] = u;
        } else {
            Stmt *s = parse_stmt(&p);
            if (err->error) break;
            stmt_list_push(&prog->top, &prog->ntop, s);
        }
        if (cur(&p)->kind == TK_NL) {
            skip_nl(&p);
            continue;
        }
        if (accept_op(&p, ";")) continue;
        if (accept_op(&p, ".")) continue;
        if (cur(&p)->kind == TK_EOF) break;
        parse_error(&p, "顶层语句之后缺少换行或分号");
        break;
    }

    tokvec_free(&tv);
    if (err->error) {
        err->hit_eof = p.hit_eof;
        /* Program 的 AST 直接泄漏；解析失败时进程通常随即退出或回到 REPL。 */
        return NULL;
    }
    return prog;
}

/* ========================================================================== */
/* 值转换与比较                                                                */
/* ========================================================================== */

static void json_escape(Buf *b, const char *s, size_t n) {
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        switch (c) {
        case '"': buf_puts(b, "\\\""); break;
        case '\\': buf_puts(b, "\\\\"); break;
        case '\b': buf_puts(b, "\\b"); break;
        case '\f': buf_puts(b, "\\f"); break;
        case '\n': buf_puts(b, "\\n"); break;
        case '\r': buf_puts(b, "\\r"); break;
        case '\t': buf_puts(b, "\\t"); break;
        default:
            if (c < 0x20) buf_putf(b, "\\u%04x", c);
            else buf_putc(b, (char)c);
            break;
        }
    }
}

static void json_write(Buf *b, Value v);

static void json_write(Buf *b, Value v) {
    switch (v.t) {
    case T_NIL:
        buf_puts(b, "null");
        break;
    case T_BOOL:
        buf_puts(b, v.u.b ? "true" : "false");
        break;
    case T_INT:
        buf_putf(b, "%lld", v.u.i);
        break;
    case T_FLOAT: {
        double f = v.u.f;
        if (isnan(f)) {
            buf_puts(b, "null");
        } else if (isinf(f)) {
            buf_puts(b, f < 0 ? "-1e999" : "1e999");
        } else if (fabs(f) < 9.0e18 && f == (double)(long long)f) {
            buf_putf(b, "%lld", (long long)f);
        } else {
            char tmp[64];
            snprintf(tmp, sizeof(tmp), "%.6f", f);
            char *dot = strchr(tmp, '.');
            if (dot) {
                char *end = tmp + strlen(tmp) - 1;
                while (end > dot && *end == '0') *end-- = '\0';
                if (end == dot) *end = '\0';
            }
            buf_puts(b, tmp);
        }
        break;
    }
    case T_STR: {
        Str *s = (Str *)v.u.o;
        buf_putc(b, '"');
        json_escape(b, s->s, s->len);
        buf_putc(b, '"');
        break;
    }
    case T_LIST: {
        List *l = (List *)v.u.o;
        buf_putc(b, '[');
        for (size_t i = 0; i < l->len; i++) {
            if (i) buf_putc(b, ',');
            json_write(b, l->items[i]);
        }
        buf_putc(b, ']');
        break;
    }
    case T_DICT: {
        Dict *d = (Dict *)v.u.o;
        buf_putc(b, '{');
        for (size_t i = 0; i < d->len; i++) {
            if (i) buf_putc(b, ',');
            buf_putc(b, '"');
            json_escape(b, d->pairs[i].key, strlen(d->pairs[i].key));
            buf_puts(b, "\":");
            json_write(b, d->pairs[i].val);
        }
        buf_putc(b, '}');
        break;
    }
    }
}

/* 顶层字符串不加引号；nil 为空串。列表/对象写成 JSON。 */
static char *val_to_string(Value v, size_t *outlen) {
    Buf b;
    buf_init(&b);
    if (v.t == T_STR) {
        Str *s = (Str *)v.u.o;
        buf_put(&b, s->s, s->len);
    } else if (v.t == T_NIL) {
        /* 空 */
    } else if (v.t == T_LIST || v.t == T_DICT) {
        json_write(&b, v);
    } else {
        json_write(&b, v);
    }
    return buf_take(&b, outlen);
}

/* 用于 REPL 回显：字符串带引号。 */
static char *val_to_repr(Value v, size_t *outlen) {
    Buf b;
    buf_init(&b);
    json_write(&b, v);
    return buf_take(&b, outlen);
}

static int val_truthy(Value v) {
    switch (v.t) {
    case T_NIL: return 0;
    case T_BOOL: return v.u.b;
    case T_INT: return v.u.i != 0;
    case T_FLOAT: return v.u.f != 0.0;
    case T_STR: return ((Str *)v.u.o)->len != 0;
    case T_LIST: return ((List *)v.u.o)->len != 0;
    case T_DICT: return ((Dict *)v.u.o)->len != 0;
    }
    return 0;
}

static double num_to_double(Value v, double def) {
    switch (v.t) {
    case T_BOOL: return v.u.b ? 1.0 : 0.0;
    case T_INT: return (double)v.u.i;
    case T_FLOAT: return v.u.f;
    case T_STR: {
        Str *s = (Str *)v.u.o;
        char *tmp = xstrndup(s->s, s->len);
        char *p = tmp;
        while (*p && isspace((unsigned char)*p)) p++;
        char *end = p + strlen(p);
        while (end > p && isspace((unsigned char)end[-1])) *--end = '\0';
        if (!*p) {
            free(tmp);
            return def;
        }
        errno = 0;
        char *stop = NULL;
        double d = strtod(p, &stop);
        if (stop == p || *stop != '\0' || errno == ERANGE) {
            free(tmp);
            return def;
        }
        free(tmp);
        return d;
    }
    default:
        return def;
    }
}

static long long num_to_int(Value v, long long def) {
    switch (v.t) {
    case T_BOOL: return v.u.b ? 1 : 0;
    case T_INT: return v.u.i;
    case T_FLOAT:
        if (isnan(v.u.f) || isinf(v.u.f)) return def;
        return (long long)v.u.f;
    case T_STR: {
        double d = num_to_double(v, (double)def);
        if (d > (double)LLONG_MAX || d < (double)LLONG_MIN) return def;
        return (long long)d;
    }
    default:
        return def;
    }
}

static int is_numeric(Value v) {
    return v.t == T_BOOL || v.t == T_INT || v.t == T_FLOAT;
}

static int num_is_int(Value v) {
    return v.t == T_BOOL || v.t == T_INT;
}

static int val_equal(Value a, Value b) {
    if (is_numeric(a) && is_numeric(b)) {
        if (a.t == T_FLOAT || b.t == T_FLOAT)
            return num_to_double(a, 0) == num_to_double(b, 0);
        return num_to_int(a, 0) == num_to_int(b, 0);
    }
    if (a.t != b.t) return 0;
    switch (a.t) {
    case T_NIL:
        return 1;
    case T_BOOL:
        return a.u.b == b.u.b;
    case T_STR: {
        Str *x = (Str *)a.u.o, *y = (Str *)b.u.o;
        return x->len == y->len && memcmp(x->s, y->s, x->len) == 0;
    }
    case T_LIST: {
        List *x = (List *)a.u.o, *y = (List *)b.u.o;
        if (x->len != y->len) return 0;
        for (size_t i = 0; i < x->len; i++)
            if (!val_equal(x->items[i], y->items[i])) return 0;
        return 1;
    }
    case T_DICT: {
        Dict *x = (Dict *)a.u.o, *y = (Dict *)b.u.o;
        if (x->len != y->len) return 0;
        for (size_t i = 0; i < x->len; i++) {
            Value other = dict_get(b, x->pairs[i].key);
            int ok = other.t != T_NIL && val_equal(x->pairs[i].val, other);
            val_release(other);
            if (!ok) return 0;
        }
        return 1;
    }
    default:
        return 0;
    }
}

/* -1/0/1；不可比较时返回 2。 */
static int val_compare(Value a, Value b) {
    if (is_numeric(a) && is_numeric(b)) {
        double x = num_to_double(a, 0), y = num_to_double(b, 0);
        return x < y ? -1 : (x > y ? 1 : 0);
    }
    if (a.t == T_STR && b.t == T_STR) {
        Str *x = (Str *)a.u.o, *y = (Str *)b.u.o;
        size_t n = x->len < y->len ? x->len : y->len;
        int c = memcmp(x->s, y->s, n);
        if (c < 0) return -1;
        if (c > 0) return 1;
        return x->len < y->len ? -1 : (x->len > y->len ? 1 : 0);
    }
    return 2;
}

static int str_contains(const char *hay, size_t hlen, const char *needle,
                        size_t nlen) {
    if (nlen == 0) return 1;
    if (nlen > hlen) return 0;
    for (size_t i = 0; i + nlen <= hlen; i++)
        if (memcmp(hay + i, needle, nlen) == 0) return 1;
    return 0;
}

/* ========================================================================== */
/* 运行时                                                                      */
/* ========================================================================== */

typedef struct Rt {
    Env *global;
    Unit **funcs;
    size_t nfunc, capfunc;
    Unit **ifaces;
    size_t niface, capiface;
    int depth;
    int loading_file;
    Err err;
    Value echo;
    int has_echo;
    char **args;
    int nargs;
} Rt;

static int exec_program(Rt *rt, Program *prog, int echo);

static void rt_error(Rt *rt, int code, int line, const char *fmt, ...) {
    if (rt->err.error) return;
    rt->err.error = 1;
    rt->err.code = code;
    rt->err.line = line;
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(rt->err.msg, sizeof(rt->err.msg), fmt, ap);
    va_end(ap);
}

static Unit *unit_find(Unit **arr, size_t n, const char *name) {
    for (size_t i = 0; i < n; i++)
        if (!strcmp(arr[i]->name, name)) return arr[i];
    return NULL;
}

static int unit_put(Rt *rt, UnitKind kind, Unit *u) {
    Unit ***arr = kind == U_INTERFACE ? &rt->ifaces : &rt->funcs;
    size_t *n = kind == U_INTERFACE ? &rt->niface : &rt->nfunc;
    size_t *cap = kind == U_INTERFACE ? &rt->capiface : &rt->capfunc;
    for (size_t i = 0; i < *n; i++) {
        if (!strcmp((*arr)[i]->name, u->name)) {
            if (rt->loading_file) {
                rt_error(rt, 400, u->line, "%s重复：%s",
                         kind == U_INTERFACE ? "接口" : "法则", u->name);
                return 0;
            }
            (*arr)[i] = u; /* REPL 中允许重定义；旧 AST 留给进程结束。 */
            return 1;
        }
    }
    if (*n == *cap) {
        *cap = *cap ? *cap * 2 : 16;
        *arr = xrealloc(*arr, *cap * sizeof(Unit *));
    }
    (*arr)[(*n)++] = u;
    return 1;
}

/* ========================================================================== */
/* 求值                                                                        */
/* ========================================================================== */

static Value eval_expr(Rt *rt, Expr *e, Env *env);

typedef enum {
    FLOW_NORMAL = 0,
    FLOW_RETURN,
    FLOW_BREAK,
    FLOW_CONTINUE,
    FLOW_ERROR
} Flow;

static Flow exec_block(Rt *rt, Env *env, Stmt **body, size_t n, Value *ret);

static Value make_char_value(const char *s, size_t n, long long index) {
    size_t count = utf8_count(s, n);
    if (index < 0) index += (long long)count;
    if (index < 0 || index >= (long long)count) return v_str("");
    size_t start = utf8_offset(s, n, index);
    size_t end = utf8_offset(s, n, index + 1);
    return v_str_n(s + start, end - start);
}

static Value str_index_value(Value target, long long index) {
    Str *s = (Str *)target.u.o;
    return make_char_value(s->s, s->len, index);
}

static Value list_index_value(Value target, long long index) {
    List *l = (List *)target.u.o;
    if (index < 0) index += (long long)l->len;
    if (index < 0 || index >= (long long)l->len) return v_nil();
    return val_copy(l->items[index]);
}

static Value eval_binary(Rt *rt, Expr *e, Env *env) {
    BinaryOp op = e->as.binary.op;
    if (op == B_AND || op == B_OR) {
        Value left = eval_expr(rt, e->as.binary.a, env);
        if (rt->err.error) {
            val_release(left);
            return v_nil();
        }
        int truth = val_truthy(left);
        val_release(left);
        if (op == B_AND && !truth) return v_bool(0);
        if (op == B_OR && truth) return v_bool(1);
        Value right = eval_expr(rt, e->as.binary.b, env);
        if (rt->err.error) {
            val_release(right);
            return v_nil();
        }
        int result = val_truthy(right);
        val_release(right);
        return v_bool(result);
    }

    Value a = eval_expr(rt, e->as.binary.a, env);
    if (rt->err.error) {
        val_release(a);
        return v_nil();
    }
    Value b = eval_expr(rt, e->as.binary.b, env);
    if (rt->err.error) {
        val_release(a);
        val_release(b);
        return v_nil();
    }

    Value out = v_nil();
    switch (op) {
    case B_ADD:
        if (a.t == T_STR || b.t == T_STR) {
            size_t la, lb;
            char *sa = val_to_string(a, &la);
            char *sb = val_to_string(b, &lb);
            char *s = xmalloc(la + lb + 1);
            memcpy(s, sa, la);
            memcpy(s + la, sb, lb);
            s[la + lb] = '\0';
            out = v_str_take(s, la + lb);
            free(sa);
            free(sb);
        } else if (num_is_int(a) && num_is_int(b)) {
            out = v_int(num_to_int(a, 0) + num_to_int(b, 0));
        } else {
            out = v_float(num_to_double(a, 0) + num_to_double(b, 0));
        }
        break;
    case B_SUB:
        if (num_is_int(a) && num_is_int(b))
            out = v_int(num_to_int(a, 0) - num_to_int(b, 0));
        else
            out = v_float(num_to_double(a, 0) - num_to_double(b, 0));
        break;
    case B_MUL:
        if (num_is_int(a) && num_is_int(b))
            out = v_int(num_to_int(a, 0) * num_to_int(b, 0));
        else
            out = v_float(num_to_double(a, 0) * num_to_double(b, 0));
        break;
    case B_DIV: {
        double d = num_to_double(b, 0);
        if (d == 0.0)
            rt_error(rt, 400, e->line, "不能除以零");
        else
            out = v_float(num_to_double(a, 0) / d);
        break;
    }
    case B_MOD: {
        if (num_is_int(a) && num_is_int(b)) {
            long long x = num_to_int(a, 0), y = num_to_int(b, 0);
            if (y == 0)
                rt_error(rt, 400, e->line, "不能对零取余");
            else {
                long long r = x % y;
                if (r != 0 && ((r < 0) != (y < 0))) r += y;
                out = v_int(r);
            }
        } else {
            double x = num_to_double(a, 0), y = num_to_double(b, 0);
            if (y == 0.0)
                rt_error(rt, 400, e->line, "不能对零取余");
            else {
                double r = fmod(x, y);
                if (r != 0.0 && ((r < 0) != (y < 0))) r += y;
                out = v_float(r);
            }
        }
        break;
    }
    case B_EQ:
        out = v_bool(val_equal(a, b));
        break;
    case B_NE:
        out = v_bool(!val_equal(a, b));
        break;
    case B_LT:
    case B_GT:
    case B_LE:
    case B_GE: {
        int cmp = val_compare(a, b);
        if (cmp == 2) {
            rt_error(rt, 400, e->line, "无法比较这两种值");
        } else if (op == B_LT)
            out = v_bool(cmp < 0);
        else if (op == B_GT)
            out = v_bool(cmp > 0);
        else if (op == B_LE)
            out = v_bool(cmp <= 0);
        else
            out = v_bool(cmp >= 0);
        break;
    }
    case B_CONTAINS: {
        if (a.t == T_DICT) {
            size_t len = 0;
            char *key = val_to_string(b, &len);
            out = v_bool(dict_has(a, key));
            free(key);
        } else if (a.t == T_LIST) {
            List *l = (List *)a.u.o;
            int found = 0;
            for (size_t i = 0; i < l->len; i++) {
                if (val_equal(b, l->items[i])) {
                    found = 1;
                    break;
                }
            }
            out = v_bool(found);
        } else if (a.t == T_STR) {
            size_t blen = 0;
            char *bs = val_to_string(b, &blen);
            Str *str = (Str *)a.u.o;
            out = v_bool(str_contains(str->s, str->len, bs, blen));
            free(bs);
        } else {
            out = v_bool(0);
        }
        break;
    }
    case B_IN: {
        if (b.t == T_DICT) {
            size_t len = 0;
            char *key = val_to_string(a, &len);
            out = v_bool(dict_has(b, key));
            free(key);
        } else if (b.t == T_LIST) {
            List *l = (List *)b.u.o;
            int found = 0;
            for (size_t i = 0; i < l->len; i++) {
                if (val_equal(a, l->items[i])) {
                    found = 1;
                    break;
                }
            }
            out = v_bool(found);
        } else if (b.t == T_STR) {
            size_t alen = 0;
            char *as = val_to_string(a, &alen);
            Str *s = (Str *)b.u.o;
            out = v_bool(str_contains(s->s, s->len, as, alen));
            free(as);
        } else {
            out = v_bool(0);
        }
        break;
    }
    default:
        rt_error(rt, 500, e->line, "未知运算符");
        break;
    }

    val_release(a);
    val_release(b);
    return out;
}

static Value eval_call(Rt *rt, Expr *e, Env *env);

static Value eval_expr(Rt *rt, Expr *e, Env *env) {
    if (!e) return v_nil();
    switch (e->kind) {
    case E_LITERAL:
        switch (e->as.lit.t) {
        case T_NIL: return v_nil();
        case T_BOOL: return v_bool(e->as.lit.b);
        case T_INT: return v_int(e->as.lit.i);
        case T_FLOAT: return v_float(e->as.lit.f);
        case T_STR:
            return v_str_n(e->as.lit.s ? e->as.lit.s : "",
                           e->as.lit.slen);
        default:
            return v_nil();
        }
    case E_VAR: {
        Value v = env_get(env, e->as.var);
        if (v.t == T_NIL) {
            /* 区分“值为空”和“未定义” */
            int found = 0;
            for (Env *cur = env; cur && !found; cur = cur->parent)
                for (Binding *b = cur->head; b; b = b->next)
                    if (!strcmp(b->name, e->as.var)) {
                        found = 1;
                        break;
                    }
            if (!found) {
                rt_error(rt, 500, e->line, "变量不存在：%s", e->as.var);
                return v_nil();
            }
        }
        return v;
    }
    case E_LIST: {
        Value out = v_list_new();
        for (size_t i = 0; i < e->as.list.len; i++) {
            Value item = eval_expr(rt, e->as.list.items[i], env);
            if (rt->err.error) {
                val_release(item);
                val_release(out);
                return v_nil();
            }
            list_push(out, item);
        }
        return out;
    }
    case E_DICT: {
        Value out = v_dict_new();
        for (size_t i = 0; i < e->as.dict.len; i++) {
            Value item = eval_expr(rt, e->as.dict.entries[i].value, env);
            if (rt->err.error) {
                val_release(item);
                val_release(out);
                return v_nil();
            }
            dict_set(out, e->as.dict.entries[i].key, item);
        }
        return out;
    }
    case E_UNARY: {
        Value v = eval_expr(rt, e->as.unary.a, env);
        if (rt->err.error) {
            val_release(v);
            return v_nil();
        }
        Value out;
        if (e->as.unary.op == U_NOT)
            out = v_bool(!val_truthy(v));
        else if (num_is_int(v))
            out = v_int(-num_to_int(v, 0));
        else
            out = v_float(-num_to_double(v, 0));
        val_release(v);
        return out;
    }
    case E_BINARY:
        return eval_binary(rt, e, env);
    case E_CALL:
        return eval_call(rt, e, env);
    case E_MEMBER: {
        Value target = eval_expr(rt, e->as.member.target, env);
        if (rt->err.error) {
            val_release(target);
            return v_nil();
        }
        Value out = v_nil();
        if (target.t == T_DICT) {
            out = dict_get(target, e->as.member.name);
        } else if (!strcmp(e->as.member.name, "长度") ||
                   !strcmp(e->as.member.name, "changdu") ||
                   !strcmp(e->as.member.name, "length")) {
            if (target.t == T_LIST)
                out = v_int((long long)((List *)target.u.o)->len);
            else if (target.t == T_STR) {
                Str *s = (Str *)target.u.o;
                out = v_int((long long)utf8_count(s->s, s->len));
            } else if (target.t == T_DICT)
                out = v_int((long long)((Dict *)target.u.o)->len);
            else
                out = v_int(0);
        } else if (target.t == T_LIST || target.t == T_STR) {
            int digits = 1;
            for (const char *p = e->as.member.name; *p; p++)
                if (*p < '0' || *p > '9') digits = 0;
            if (digits) {
                long long idx = strtoll(e->as.member.name, NULL, 10);
                out = target.t == T_LIST ? list_index_value(target, idx)
                                         : str_index_value(target, idx);
            }
        }
        val_release(target);
        return out;
    }
    case E_INDEX: {
        Value target = eval_expr(rt, e->as.index.target, env);
        if (rt->err.error) {
            val_release(target);
            return v_nil();
        }
        Value index = eval_expr(rt, e->as.index.index, env);
        if (rt->err.error) {
            val_release(target);
            val_release(index);
            return v_nil();
        }
        Value out = v_nil();
        if (target.t == T_DICT) {
            size_t len = 0;
            char *key = val_to_string(index, &len);
            out = dict_get(target, key);
            free(key);
        } else if (target.t == T_LIST) {
            out = list_index_value(target, num_to_int(index, 0));
        } else if (target.t == T_STR) {
            out = str_index_value(target, num_to_int(index, 0));
        }
        val_release(target);
        val_release(index);
        return out;
    }
    }
    return v_nil();
}

/* ========================================================================== */
/* 调用与语句执行                                                              */
/* ========================================================================== */

typedef Value (*BuiltinFn)(Rt *rt, int argc, Value *argv);
typedef struct {
    const char *name;
    BuiltinFn fn;
} Builtin;

static Value call_builtin(Rt *rt, const char *name, int argc, Value *argv);

static Value call_unit_impl(Rt *rt, Unit *u, int argc, Value *argv) {
    if (rt->depth >= 256) {
        rt_error(rt, 500, u->line, "调用层级过深");
        return v_nil();
    }
    rt->depth++;
    Env *env = env_new(rt->global);
    for (size_t i = 0; i < u->nparams; i++) {
        Value v = i < (size_t)argc ? val_deep_copy(argv[i]) : v_nil();
        env_define(env, u->params[i], v);
    }
    Value ret = v_nil();
    Flow flow = exec_block(rt, env, u->body, u->nbody, &ret);
    if (flow == FLOW_ERROR) {
        val_release(ret);
        ret = v_nil();
    } else if (flow == FLOW_BREAK || flow == FLOW_CONTINUE) {
        rt_error(rt, 500, u->line, "跳出/继续只能出现在遍历中");
        val_release(ret);
        ret = v_nil();
    }
    env_free(env);
    rt->depth--;
    return ret;
}

static Value eval_call(Rt *rt, Expr *e, Env *env) {
    size_t n = e->as.call.len;
    Value *args = n ? xmalloc(n * sizeof(Value)) : NULL;
    for (size_t i = 0; i < n; i++) {
        args[i] = eval_expr(rt, e->as.call.args[i], env);
        if (rt->err.error) {
            for (size_t j = 0; j <= i; j++) val_release(args[j]);
            free(args);
            return v_nil();
        }
    }
    Value out = v_nil();
    Unit *u = unit_find(rt->funcs, rt->nfunc, e->as.call.name);
    if (u) {
        out = call_unit_impl(rt, u, (int)n, args);
    } else {
        out = call_builtin(rt, e->as.call.name, (int)n, args);
    }
    for (size_t i = 0; i < n; i++) val_release(args[i]);
    free(args);
    return out;
}

static Flow exec_stmt(Rt *rt, Env *env, Stmt *s, Value *ret) {
    switch (s->kind) {
    case S_LING: {
        Value v = eval_expr(rt, s->as.ling.expr, env);
        if (rt->err.error) {
            val_release(v);
            return FLOW_ERROR;
        }
        if (s->as.ling.assign)
            env_assign(env, s->as.ling.name, v);
        else
            env_define(env, s->as.ling.name, v);
        return FLOW_NORMAL;
    }
    case S_RETURN: {
        Value v = s->as.ret.expr ? eval_expr(rt, s->as.ret.expr, env) : v_nil();
        if (rt->err.error) {
            val_release(v);
            return FLOW_ERROR;
        }
        *ret = v;
        return FLOW_RETURN;
    }
    case S_IF: {
        for (size_t i = 0; i < s->as.iff.nbranches; i++) {
            Branch *b = &s->as.iff.branches[i];
            Value cond = eval_expr(rt, b->cond, env);
            if (rt->err.error) {
                val_release(cond);
                return FLOW_ERROR;
            }
            int truth = val_truthy(cond);
            val_release(cond);
            if (truth) {
                Flow f = exec_block(rt, env, b->body, b->nbody, ret);
                if (f != FLOW_NORMAL) return f;
                return FLOW_NORMAL;
            }
        }
        if (s->as.iff.otherwise) {
            Flow f = exec_block(rt, env, s->as.iff.otherwise,
                                s->as.iff.notherwise, ret);
            if (f != FLOW_NORMAL) return f;
        }
        return FLOW_NORMAL;
    }
    case S_FOR: {
        Value source = eval_expr(rt, s->as.loop.source, env);
        if (rt->err.error) {
            val_release(source);
            return FLOW_ERROR;
        }
        env_define(env, s->as.loop.names[0], v_nil());
        if (s->as.loop.nnames == 2)
            env_define(env, s->as.loop.names[1], v_nil());

        int done = 0;
        if (source.t == T_DICT) {
            Dict *d = (Dict *)source.u.o;
            for (size_t i = 0; i < d->len && !done; i++) {
                Value val = val_copy(d->pairs[i].val);
                if (s->as.loop.nnames == 1)
                    env_assign(env, s->as.loop.names[0], val);
                else {
                    env_assign(env, s->as.loop.names[0],
                               v_str(d->pairs[i].key));
                    env_assign(env, s->as.loop.names[1], val);
                }
                Flow f = exec_block(rt, env, s->as.loop.body,
                                    s->as.loop.nbody, ret);
                if (f == FLOW_BREAK) done = 1;
                else if (f == FLOW_CONTINUE) continue;
                else if (f != FLOW_NORMAL) {
                    val_release(source);
                    return f;
                }
            }
        } else if (source.t == T_LIST) {
            List *l = (List *)source.u.o;
            for (size_t i = 0; i < l->len; i++) {
                Value val = val_copy(l->items[i]);
                if (s->as.loop.nnames == 1)
                    env_assign(env, s->as.loop.names[0], val);
                else {
                    env_assign(env, s->as.loop.names[0],
                               v_int((long long)i));
                    env_assign(env, s->as.loop.names[1], val);
                }
                Flow f = exec_block(rt, env, s->as.loop.body,
                                    s->as.loop.nbody, ret);
                if (f == FLOW_BREAK) break;
                if (f == FLOW_CONTINUE) continue;
                if (f != FLOW_NORMAL) {
                    val_release(source);
                    return f;
                }
            }
        } else if (source.t == T_STR) {
            Str *str = (Str *)source.u.o;
            size_t count = utf8_count(str->s, str->len);
            for (size_t i = 0; i < count; i++) {
                size_t a = utf8_offset(str->s, str->len, (long long)i);
                size_t b = utf8_offset(str->s, str->len, (long long)i + 1);
                Value val = v_str_n(str->s + a, b - a);
                if (s->as.loop.nnames == 1)
                    env_assign(env, s->as.loop.names[0], val);
                else {
                    env_assign(env, s->as.loop.names[0],
                               v_int((long long)i));
                    env_assign(env, s->as.loop.names[1], val);
                }
                Flow f = exec_block(rt, env, s->as.loop.body,
                                    s->as.loop.nbody, ret);
                if (f == FLOW_BREAK) break;
                if (f == FLOW_CONTINUE) continue;
                if (f != FLOW_NORMAL) {
                    val_release(source);
                    return f;
                }
            }
        } else if (source.t == T_INT || source.t == T_FLOAT ||
                   source.t == T_BOOL) {
            long long lim = num_to_int(source, 0);
            if (lim < 0) lim = 0;
            for (long long i = 0; i < lim; i++) {
                Value val = v_int(i);
                if (s->as.loop.nnames == 1)
                    env_assign(env, s->as.loop.names[0], val);
                else {
                    env_assign(env, s->as.loop.names[0], v_int(i));
                    env_assign(env, s->as.loop.names[1], val);
                }
                Flow f = exec_block(rt, env, s->as.loop.body,
                                    s->as.loop.nbody, ret);
                if (f == FLOW_BREAK) break;
                if (f == FLOW_CONTINUE) continue;
                if (f != FLOW_NORMAL) {
                    val_release(source);
                    return f;
                }
            }
        }
        val_release(source);
        return FLOW_NORMAL;
    }
    case S_BREAK:
        return FLOW_BREAK;
    case S_CONTINUE:
        return FLOW_CONTINUE;
    case S_THROW: {
        Value v = eval_expr(rt, s->as.throw_.expr, env);
        if (rt->err.error) {
            val_release(v);
            return FLOW_ERROR;
        }
        int code = 400;
        char *msg = NULL;
        if (v.t == T_DICT) {
            Value m = dict_get(v, "xiaoxi");
            Value c = dict_get(v, "ma");
            if (m.t != T_NIL) msg = val_to_string(m, NULL);
            if (c.t != T_NIL) code = (int)num_to_int(c, 400);
            val_release(m);
            val_release(c);
        }
        if (!msg) msg = val_to_string(v, NULL);
        rt_error(rt, code, s->line, "%s", msg);
        free(msg);
        val_release(v);
        return FLOW_ERROR;
    }
    case S_REQUIRE: {
        Value cond = eval_expr(rt, s->as.require_.expr, env);
        if (rt->err.error) {
            val_release(cond);
            return FLOW_ERROR;
        }
        int truth = val_truthy(cond);
        val_release(cond);
        if (truth) return FLOW_NORMAL;
        char *msg = NULL;
        if (s->as.require_.msg) {
            Value m = eval_expr(rt, s->as.require_.msg, env);
            if (rt->err.error) {
                val_release(m);
                return FLOW_ERROR;
            }
            msg = val_to_string(m, NULL);
            val_release(m);
        }
        rt_error(rt, 400, s->line, "%s", msg ? msg : "条件未通过");
        free(msg);
        return FLOW_ERROR;
    }
    case S_EXPR: {
        Value v = eval_expr(rt, s->as.expr.expr, env);
        if (rt->err.error) {
            val_release(v);
            return FLOW_ERROR;
        }
        val_release(v);
        return FLOW_NORMAL;
    }
    }
    return FLOW_ERROR;
}

static Flow exec_block(Rt *rt, Env *env, Stmt **body, size_t n, Value *ret) {
    for (size_t i = 0; i < n; i++) {
        Flow f = exec_stmt(rt, env, body[i], ret);
        if (f != FLOW_NORMAL) return f;
    }
    return FLOW_NORMAL;
}

static int exec_program(Rt *rt, Program *prog, int echo) {
    for (size_t i = 0; i < prog->nunits; i++) {
        if (!unit_put(rt, prog->units[i]->kind, prog->units[i]))
            return 0;
    }
    for (size_t i = 0; i < prog->ntop; i++) {
        Stmt *s = prog->top[i];
        if (echo && s->kind == S_EXPR) {
            Value v = eval_expr(rt, s->as.expr.expr, rt->global);
            if (rt->err.error) {
                val_release(v);
                return 0;
            }
            size_t len = 0;
            char *text = val_to_repr(v, &len);
            if (v.t != T_NIL) {
                fwrite(text, 1, len, stdout);
                fputc('\n', stdout);
            }
            free(text);
            val_release(v);
            continue;
        }
        Value ret = v_nil();
        Flow f = exec_stmt(rt, rt->global, s, &ret);
        if (f == FLOW_RETURN) {
            rt_error(rt, 500, s->line, "返回只能出现在法则或接口中");
            val_release(ret);
            return 0;
        }
        if (f == FLOW_BREAK || f == FLOW_CONTINUE) {
            rt_error(rt, 500, s->line, "跳出/继续只能出现在遍历中");
            return 0;
        }
        if (f == FLOW_ERROR) return 0;
    }
    return 1;
}

/* ========================================================================== */
/* 内置函数                                                                    */
/* ========================================================================== */

static Value arg_value(int argc, Value *argv, int i) {
    return i < argc ? argv[i] : v_nil();
}

static char *arg_text(int argc, Value *argv, int i, size_t *len) {
    return val_to_string(arg_value(argc, argv, i), len);
}

static long long arg_int(int argc, Value *argv, int i, long long def) {
    return num_to_int(arg_value(argc, argv, i), def);
}

static double arg_num(int argc, Value *argv, int i, double def) {
    return num_to_double(arg_value(argc, argv, i), def);
}

static Value b_text(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *s = arg_text(argc, argv, 0, &len);
    return v_str_take(s, len);
}

static Value b_int(Rt *rt, int argc, Value *argv) {
    (void)rt;
    return v_int(arg_int(argc, argv, 0, 0));
}

static Value b_float(Rt *rt, int argc, Value *argv) {
    (void)rt;
    return v_float(arg_num(argc, argv, 0, 0));
}

static Value b_number(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value v = arg_value(argc, argv, 0);
    if (v.t == T_INT || v.t == T_BOOL) return v_int(num_to_int(v, 0));
    if (v.t == T_FLOAT) return v_float(v.u.f);
    if (v.t == T_STR) {
        size_t len = 0;
        char *s = val_to_string(v, &len);
        int is_float = memchr(s, '.', len) != NULL;
        Value out = is_float ? v_float(num_to_double(v, 0))
                             : v_int(num_to_int(v, 0));
        free(s);
        return out;
    }
    return v_int(0);
}

static Value b_len(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value v = arg_value(argc, argv, 0);
    if (v.t == T_STR) return v_int((long long)utf8_count(((Str *)v.u.o)->s,
                                                          ((Str *)v.u.o)->len));
    if (v.t == T_LIST) return v_int((long long)((List *)v.u.o)->len);
    if (v.t == T_DICT) return v_int((long long)((Dict *)v.u.o)->len);
    return v_int(0);
}

static Value b_trim(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *s = arg_text(argc, argv, 0, &len);
    size_t start = 0;
    while (start < len) {
        size_t adv = 0;
        unsigned cp = 0;
        utf8_decode((const unsigned char *)s + start, len - start, &adv, &cp);
        if (!cp_is_space(cp)) break;
        start += adv ? adv : 1;
    }
    size_t end = len;
    while (end > start) {
        size_t pos = end - 1;
        while (pos > start && ((unsigned char)s[pos] & 0xC0) == 0x80) pos--;
        size_t adv = 0;
        unsigned cp = 0;
        utf8_decode((const unsigned char *)s + pos, end - pos, &adv, &cp);
        if (!cp_is_space(cp)) break;
        end = pos;
    }
    Value out = v_str_n(s + start, end - start);
    free(s);
    return out;
}

static Value b_lower(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *s = arg_text(argc, argv, 0, &len);
    for (size_t i = 0; i < len; i++)
        if (s[i] >= 'A' && s[i] <= 'Z') s[i] = (char)(s[i] - 'A' + 'a');
    return v_str_take(s, len);
}

static Value b_upper(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *s = arg_text(argc, argv, 0, &len);
    for (size_t i = 0; i < len; i++)
        if (s[i] >= 'a' && s[i] <= 'z') s[i] = (char)(s[i] - 'a' + 'A');
    return v_str_take(s, len);
}

static Value b_replace(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t tlen = 0, olen = 0, nlen = 0;
    char *text = arg_text(argc, argv, 0, &tlen);
    char *old = arg_text(argc, argv, 1, &olen);
    char *neu = arg_text(argc, argv, 2, &nlen);
    if (olen == 0) {
        free(old);
        free(neu);
        return v_str_take(text, tlen);
    }
    Buf b;
    buf_init(&b);
    size_t i = 0;
    while (i < tlen) {
        if (i + olen <= tlen && memcmp(text + i, old, olen) == 0) {
            buf_put(&b, neu, nlen);
            i += olen;
        } else {
            buf_putc(&b, text[i]);
            i++;
        }
    }
    free(text);
    free(old);
    free(neu);
    size_t outlen = 0;
    char *out = buf_take(&b, &outlen);
    return v_str_take(out, outlen);
}

static Value b_split(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t tlen = 0, slen = 0;
    char *text = arg_text(argc, argv, 0, &tlen);
    char *sep = arg_text(argc, argv, 1, &slen);
    Value out = v_list_new();
    if (slen == 0) {
        size_t i = 0;
        while (i < tlen) {
            size_t adv = 0;
            unsigned cp = 0;
            utf8_decode((const unsigned char *)text + i, tlen - i, &adv, &cp);
            if (!adv) adv = 1;
            list_push(out, v_str_n(text + i, adv));
            i += adv;
        }
    } else {
        size_t start = 0, i = 0;
        while (i + slen <= tlen) {
            if (memcmp(text + i, sep, slen) == 0) {
                list_push(out, v_str_n(text + start, i - start));
                i += slen;
                start = i;
            } else {
                i++;
            }
        }
        list_push(out, v_str_n(text + start, tlen - start));
    }
    free(text);
    free(sep);
    return out;
}

static Value b_join(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value items = arg_value(argc, argv, 0);
    size_t slen = 0;
    char *sep = arg_text(argc, argv, 1, &slen);
    if (items.t != T_LIST) {
        free(sep);
        size_t len = 0;
        char *s = val_to_string(items, &len);
        return v_str_take(s, len);
    }
    Buf b;
    buf_init(&b);
    List *l = (List *)items.u.o;
    for (size_t i = 0; i < l->len; i++) {
        if (i) buf_put(&b, sep, slen);
        size_t elen = 0;
        char *s = val_to_string(l->items[i], &elen);
        buf_put(&b, s, elen);
        free(s);
    }
    free(sep);
    size_t outlen = 0;
    char *out = buf_take(&b, &outlen);
    return v_str_take(out, outlen);
}

static Value b_contains(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value needle = arg_value(argc, argv, 1);
    if (target.t == T_LIST) {
        List *l = (List *)target.u.o;
        for (size_t i = 0; i < l->len; i++)
            if (val_equal(l->items[i], needle)) return v_bool(1);
        return v_bool(0);
    }
    if (target.t == T_DICT) {
        size_t len = 0;
        char *key = val_to_string(needle, &len);
        int has = dict_has(target, key);
        free(key);
        return v_bool(has);
    }
    size_t tlen = 0, nlen = 0;
    char *text = val_to_string(target, &tlen);
    char *sub = val_to_string(needle, &nlen);
    int has = str_contains(text, tlen, sub, nlen);
    free(text);
    free(sub);
    return v_bool(has);
}

static Value b_startswith(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t tlen = 0, plen = 0;
    char *text = arg_text(argc, argv, 0, &tlen);
    char *prefix = arg_text(argc, argv, 1, &plen);
    int ok = plen <= tlen && memcmp(text, prefix, plen) == 0;
    free(text);
    free(prefix);
    return v_bool(ok);
}

static Value b_endswith(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t tlen = 0, plen = 0;
    char *text = arg_text(argc, argv, 0, &tlen);
    char *suffix = arg_text(argc, argv, 1, &plen);
    int ok = plen <= tlen && memcmp(text + tlen - plen, suffix, plen) == 0;
    free(text);
    free(suffix);
    return v_bool(ok);
}

/* 切片式下标归一化。 */
static void slice_bounds(long long *start, long long *end, long long count) {
    if (*start < 0) *start += count;
    if (*start < 0) *start = 0;
    if (*start > count) *start = count;
    if (*end < 0) *end += count;
    if (*end < 0) *end = 0;
    if (*end > count) *end = count;
    if (*end < *start) *end = *start;
}

static Value b_substr(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *text = arg_text(argc, argv, 0, &len);
    long long count = (long long)utf8_count(text, len);
    long long start = arg_int(argc, argv, 1, 0);
    long long end = count;
    if (argc > 2) {
        long long amount = arg_int(argc, argv, 2, 0);
        end = start + amount;
        slice_bounds(&start, &end, count);
    } else {
        end = count;
        slice_bounds(&start, &end, count);
    }
    size_t a = utf8_offset(text, len, start);
    size_t b = utf8_offset(text, len, end);
    Value out = v_str_n(text + a, b - a);
    free(text);
    return out;
}

static Value b_char(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *text = arg_text(argc, argv, 0, &len);
    long long index = arg_int(argc, argv, 1, 0);
    Value out = make_char_value(text, len, index);
    free(text);
    return out;
}

static Value b_repeat(Rt *rt, int argc, Value *argv) {
    size_t len = 0;
    char *text = arg_text(argc, argv, 0, &len);
    long long n = arg_int(argc, argv, 1, 0);
    if (n < 0) n = 0;
    if ((unsigned long long)n * len > 256ULL * 1024 * 1024) {
        free(text);
        rt_error(rt, 400, 0, "重复后的文本过大");
        return v_nil();
    }
    Buf b;
    buf_init(&b);
    for (long long i = 0; i < n; i++) buf_put(&b, text, len);
    free(text);
    size_t outlen = 0;
    char *out = buf_take(&b, &outlen);
    return v_str_take(out, outlen);
}

static Value b_pad(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *text = arg_text(argc, argv, 0, &len);
    long long width = arg_int(argc, argv, 1, 2);
    long long count = (long long)utf8_count(text, len);
    if (width <= count) return v_str_take(text, len);
    Buf b;
    buf_init(&b);
    for (long long i = count; i < width; i++) buf_putc(&b, '0');
    buf_put(&b, text, len);
    free(text);
    size_t outlen = 0;
    char *out = buf_take(&b, &outlen);
    return v_str_take(out, outlen);
}

static Value b_get(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value key = arg_value(argc, argv, 1);
    Value def = arg_value(argc, argv, 2);
    if (target.t == T_DICT) {
        if (key.t == T_NIL) return val_copy(def);
        size_t len = 0;
        char *k = val_to_string(key, &len);
        int has = dict_has(target, k);
        Value out = has ? dict_get(target, k) : v_nil();
        free(k);
        if (!has) return val_copy(def);
        return out;
    }
    if (target.t == T_LIST) {
        long long i = num_to_int(key, LLONG_MIN);
        if (i == LLONG_MIN) return val_copy(def);
        List *l = (List *)target.u.o;
        if (i < 0) i += (long long)l->len;
        if (i < 0 || i >= (long long)l->len) return val_copy(def);
        return val_copy(l->items[i]);
    }
    if (target.t == T_STR) {
        long long i = num_to_int(key, LLONG_MIN);
        if (i == LLONG_MIN) return val_copy(def);
        Str *s = (Str *)target.u.o;
        long long count = (long long)utf8_count(s->s, s->len);
        if (i < 0) i += count;
        if (i < 0 || i >= count) return val_copy(def);
        return make_char_value(s->s, s->len, i);
    }
    return val_copy(def);
}

static Value b_keys(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value out = v_list_new();
    if (target.t == T_DICT) {
        Dict *d = (Dict *)target.u.o;
        for (size_t i = 0; i < d->len; i++)
            list_push(out, v_str(d->pairs[i].key));
    }
    return out;
}

static Value b_values(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value out = v_list_new();
    if (target.t == T_DICT) {
        Dict *d = (Dict *)target.u.o;
        for (size_t i = 0; i < d->len; i++)
            list_push(out, val_copy(d->pairs[i].val));
    }
    return out;
}

static Value b_has(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    size_t klen = 0;
    char *key = arg_text(argc, argv, 1, &klen);
    int found = 0;
    if (target.t == T_DICT) {
        found = dict_has(target, key);
    } else if (target.t == T_LIST) {
        List *l = (List *)target.u.o;
        for (size_t i = 0; i < l->len && !found; i++) {
            size_t elen = 0;
            char *es = val_to_string(l->items[i], &elen);
            if (elen == klen && memcmp(es, key, klen) == 0) found = 1;
            free(es);
        }
    }
    free(key);
    return v_bool(found);
}

static Value b_append(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value out = v_list_new();
    if (target.t == T_LIST) {
        List *l = (List *)target.u.o;
        for (size_t i = 0; i < l->len; i++)
            list_push(out, val_copy(l->items[i]));
    }
    if (argc > 1) list_push(out, val_copy(argv[1]));
    return out;
}

static Value b_concat(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value out = v_list_new();
    for (int i = 0; i < argc; i++) {
        if (argv[i].t != T_LIST) continue;
        List *l = (List *)argv[i].u.o;
        for (size_t j = 0; j < l->len; j++)
            list_push(out, val_copy(l->items[j]));
    }
    return out;
}

static Value b_slice(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    long long start = arg_int(argc, argv, 1, 0);
    int has_end = argc > 2 && argv[2].t != T_NIL;
    long long end = has_end ? num_to_int(argv[2], 0) : 0;
    if (target.t == T_LIST) {
        List *l = (List *)target.u.o;
        long long count = (long long)l->len;
        if (!has_end) end = count;
        slice_bounds(&start, &end, count);
        Value out = v_list_new();
        for (long long i = start; i < end; i++)
            list_push(out, val_copy(l->items[i]));
        return out;
    }
    if (target.t == T_STR) {
        Str *s = (Str *)target.u.o;
        long long count = (long long)utf8_count(s->s, s->len);
        if (!has_end) end = count;
        slice_bounds(&start, &end, count);
        size_t a = utf8_offset(s->s, s->len, start);
        size_t b = utf8_offset(s->s, s->len, end);
        return v_str_n(s->s + a, b - a);
    }
    return v_list_new();
}

/* 排序上下文（单线程解释器） */
static int sort_desc = 0;
static int sort_by_field = 0;
static const char *sort_field = "";

static int sort_cmp_value(Value a, Value b) {
    if (is_numeric(a) && is_numeric(b)) {
        double x = num_to_double(a, 0), y = num_to_double(b, 0);
        return x < y ? -1 : (x > y ? 1 : 0);
    }
    size_t la = 0, lb = 0;
    char *sa = val_to_string(a, &la);
    char *sb = val_to_string(b, &lb);
    size_t n = la < lb ? la : lb;
    int c = memcmp(sa, sb, n);
    if (c == 0) c = la < lb ? -1 : (la > lb ? 1 : 0);
    free(sa);
    free(sb);
    return c;
}

static int sort_compare(const void *pa, const void *pb) {
    Value a = *(const Value *)pa;
    Value b = *(const Value *)pb;
    if (sort_by_field && a.t == T_DICT && b.t == T_DICT) {
        Value va = dict_get(a, sort_field);
        Value vb = dict_get(b, sort_field);
        int c = sort_cmp_value(va, vb);
        val_release(va);
        val_release(vb);
        return sort_desc ? -c : c;
    }
    int c = sort_cmp_value(a, b);
    return sort_desc ? -c : c;
}

static Value b_sort(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    if (target.t != T_LIST) return v_list_new();
    List *l = (List *)target.u.o;
    Value out = v_list_new();
    for (size_t i = 0; i < l->len; i++)
        list_push(out, val_copy(l->items[i]));
    size_t flen = 0;
    char *field = NULL;
    if (argc > 1 && argv[1].t != T_NIL) field = arg_text(argc, argv, 1, &flen);
    sort_desc = argc > 2 ? val_truthy(argv[2]) : 0;
    sort_by_field = field && flen > 0 && l->len > 0 && l->items[0].t == T_DICT;
    sort_field = field ? field : "";
    List *o = (List *)out.u.o;
    qsort(o->items, o->len, sizeof(Value), sort_compare);
    sort_by_field = 0;
    sort_desc = 0;
    sort_field = "";
    free(field);
    return out;
}

static Value b_reverse(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value out = v_list_new();
    if (target.t == T_LIST) {
        List *l = (List *)target.u.o;
        for (size_t i = l->len; i > 0; i--)
            list_push(out, val_copy(l->items[i - 1]));
    } else if (target.t == T_STR) {
        Str *s = (Str *)target.u.o;
        size_t count = utf8_count(s->s, s->len);
        for (size_t i = count; i > 0; i--) {
            size_t a = utf8_offset(s->s, s->len, (long long)i - 1);
            size_t b = utf8_offset(s->s, s->len, (long long)i);
            list_push(out, v_str_n(s->s + a, b - a));
        }
    }
    return out;
}

static Value b_sum(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value *items = NULL;
    size_t len = 0;
    int copied = 0;
    if (target.t == T_LIST) {
        items = ((List *)target.u.o)->items;
        len = ((List *)target.u.o)->len;
    } else if (target.t == T_DICT) {
        Dict *d = (Dict *)target.u.o;
        items = xmalloc(d->len * sizeof(Value));
        len = d->len;
        copied = 1;
        for (size_t i = 0; i < d->len; i++) items[i] = d->pairs[i].val;
    } else {
        return v_int(0);
    }
    int any_float = 0;
    double total = 0;
    long long itotal = 0;
    for (size_t i = 0; i < len; i++) {
        if (!any_float && items[i].t == T_FLOAT) {
            any_float = 1;
            total = (double)itotal;
        }
        if (any_float)
            total += num_to_double(items[i], 0);
        else
            itotal += num_to_int(items[i], 0);
    }
    if (copied) free(items);
    return any_float ? v_float(total) : v_int(itotal);
}

static Value b_avg(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    size_t len = 0;
    double total = 0;
    if (target.t == T_LIST) {
        List *l = (List *)target.u.o;
        len = l->len;
        for (size_t i = 0; i < len; i++) total += num_to_double(l->items[i], 0);
    } else if (target.t == T_DICT) {
        Dict *d = (Dict *)target.u.o;
        len = d->len;
        for (size_t i = 0; i < len; i++)
            total += num_to_double(d->pairs[i].val, 0);
    }
    if (!len) return v_int(0);
    return v_float(total / (double)len);
}

static Value b_max(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    if (target.t != T_LIST || ((List *)target.u.o)->len == 0) return v_int(0);
    List *l = (List *)target.u.o;
    Value best = l->items[0];
    double bv = num_to_double(best, 0);
    for (size_t i = 1; i < l->len; i++) {
        double v = num_to_double(l->items[i], 0);
        if (v > bv) {
            bv = v;
            best = l->items[i];
        }
    }
    return val_copy(best);
}

static Value b_min(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    if (target.t != T_LIST || ((List *)target.u.o)->len == 0) return v_int(0);
    List *l = (List *)target.u.o;
    Value best = l->items[0];
    double bv = num_to_double(best, 0);
    for (size_t i = 1; i < l->len; i++) {
        double v = num_to_double(l->items[i], 0);
        if (v < bv) {
            bv = v;
            best = l->items[i];
        }
    }
    return val_copy(best);
}

static Value b_pluck(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    size_t flen = 0;
    char *field = arg_text(argc, argv, 1, &flen);
    Value out = v_list_new();
    if (target.t == T_LIST) {
        List *l = (List *)target.u.o;
        for (size_t i = 0; i < l->len; i++) {
            if (l->items[i].t == T_DICT)
                list_push(out, dict_get(l->items[i], field));
        }
    }
    free(field);
    return out;
}

static Value b_unique(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value out = v_list_new();
    if (target.t != T_LIST) return out;
    List *l = (List *)target.u.o;
    for (size_t i = 0; i < l->len; i++) {
        int seen = 0;
        List *o = (List *)out.u.o;
        for (size_t j = 0; j < o->len; j++)
            if (val_equal(l->items[i], o->items[j])) {
                seen = 1;
                break;
            }
        if (!seen) list_push(out, val_copy(l->items[i]));
    }
    return out;
}

static Value b_indexof(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value needle = arg_value(argc, argv, 1);
    if (target.t == T_LIST) {
        List *l = (List *)target.u.o;
        for (size_t i = 0; i < l->len; i++)
            if (val_equal(l->items[i], needle)) return v_int((long long)i);
    }
    return v_int(-1);
}

static Value b_randomint(Rt *rt, int argc, Value *argv) {
    (void)rt;
    long long low = arg_int(argc, argv, 0, 0);
    long long high = argc > 1 ? arg_int(argc, argv, 1, low) : low;
    if (high < low) {
        long long t = low;
        low = high;
        high = t;
    }
    unsigned long long span = (unsigned long long)(high - low) + 1ULL;
    long long value = low + (long long)(((unsigned long long)rand() << 31) %
                                       (span ? span : 1));
    if (value > high) value = high;
    return v_int(value);
}

static Value b_pick(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    if (target.t != T_LIST || ((List *)target.u.o)->len == 0) return v_nil();
    List *l = (List *)target.u.o;
    size_t i = (size_t)(((unsigned long long)rand() << 31) % l->len);
    return val_copy(l->items[i]);
}

static Value b_shuffle(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value target = arg_value(argc, argv, 0);
    Value out = v_list_new();
    if (target.t != T_LIST) return out;
    List *l = (List *)target.u.o;
    for (size_t i = 0; i < l->len; i++)
        list_push(out, val_copy(l->items[i]));
    List *o = (List *)out.u.o;
    for (size_t i = o->len; i > 1; i--) {
        size_t j = (size_t)(((unsigned long long)rand() << 31) % i);
        Value t = o->items[i - 1];
        o->items[i - 1] = o->items[j];
        o->items[j] = t;
    }
    return out;
}

static Value b_range(Rt *rt, int argc, Value *argv) {
    (void)rt;
    long long count = arg_int(argc, argv, 0, 0);
    long long start = argc > 1 ? arg_int(argc, argv, 1, 0) : 0;
    if (count < 0) count = 0;
    Value out = v_list_new();
    for (long long i = 0; i < count; i++)
        list_push(out, v_int(start + i));
    return out;
}

static Value b_abs(Rt *rt, int argc, Value *argv) {
    (void)rt;
    Value v = arg_value(argc, argv, 0);
    if (num_is_int(v)) {
        long long i = num_to_int(v, 0);
        return v_int(i < 0 ? -i : i);
    }
    return v_float(fabs(num_to_double(v, 0)));
}

static Value b_round(Rt *rt, int argc, Value *argv) {
    (void)rt;
    double value = arg_num(argc, argv, 0, 0);
    long long digits = arg_int(argc, argv, 1, 0);
    if (digits <= 0) return v_int((long long)rint(value));
    double factor = pow(10.0, (double)digits);
    return v_float(rint(value * factor) / factor);
}

static Value b_ceil(Rt *rt, int argc, Value *argv) {
    (void)rt;
    return v_int((long long)ceil(arg_num(argc, argv, 0, 0)));
}

static Value b_floor(Rt *rt, int argc, Value *argv) {
    (void)rt;
    return v_int((long long)floor(arg_num(argc, argv, 0, 0)));
}

static Value b_minutes(Rt *rt, int argc, Value *argv) {
    (void)rt;
    long long seconds = arg_int(argc, argv, 0, 0);
    long long minutes = seconds >= 0 ? seconds / 60
                                     : (long long)floor((double)seconds / 60.0);
    return v_int(minutes);
}

static Value b_duration(Rt *rt, int argc, Value *argv) {
    (void)rt;
    long long seconds = arg_int(argc, argv, 0, 0);
    if (seconds < 0) seconds = 0;
    char tmp[64];
    snprintf(tmp, sizeof(tmp), "%lld:%02lld", seconds / 60, seconds % 60);
    return v_str(tmp);
}

/* ------------------------------- 日期 ----------------------------------- */

static long long days_from_civil(long long y, unsigned m, unsigned d) {
    y -= m <= 2;
    long long era = (y >= 0 ? y : y - 399) / 400;
    unsigned yoe = (unsigned)(y - era * 400);
    unsigned doy = (153 * (m + (m > 2 ? (unsigned)-3 : 9)) + 2) / 5 + d - 1;
    unsigned doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    return era * 146097 + (long long)doe - 719468;
}

static void civil_from_days(long long z, long long *yy, int *mm, int *dd) {
    z += 719468;
    long long era = (z >= 0 ? z : z - 146096) / 146097;
    unsigned doe = (unsigned)(z - era * 146097);
    unsigned yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    long long y = (long long)yoe + era * 400;
    unsigned doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    unsigned mp = (5 * doy + 2) / 153;
    unsigned d = doy - (153 * mp + 2) / 5 + 1;
    unsigned m = mp < 10 ? mp + 3 : mp - 9;
    y += m <= 2;
    *yy = y;
    *mm = (int)m;
    *dd = (int)d;
}

static int parse_date(const char *s, long long *y, int *m, int *d) {
    if (!s) return 0;
    long long yy;
    int mm, dd;
    if (sscanf(s, "%lld-%d-%d", &yy, &mm, &dd) != 3) return 0;
    if (mm < 1 || mm > 12 || dd < 1 || dd > 31) return 0;
    *y = yy;
    *m = mm;
    *d = dd;
    return 1;
}

static void format_date(long long z, char out[32]) {
    long long y;
    int m, d;
    civil_from_days(z, &y, &m, &d);
    snprintf(out, 32, "%04lld-%02d-%02d", y, m, d);
}

static long long today_days(void) {
    time_t now = time(NULL);
    struct tm tmv;
    if (!localtime_r(&now, &tmv)) return 0;
    return days_from_civil(tmv.tm_year + 1900, (unsigned)(tmv.tm_mon + 1),
                           (unsigned)tmv.tm_mday);
}

static Value b_today(Rt *rt, int argc, Value *argv) {
    (void)rt;
    long long offset = arg_int(argc, argv, 0, 0);
    char buf[32];
    format_date(today_days() + offset, buf);
    return v_str(buf);
}

static Value b_now(Rt *rt, int argc, Value *argv) {
    (void)rt;
    (void)argc;
    (void)argv;
    time_t now = time(NULL);
    struct tm tmv;
    char buf[64];
    if (!localtime_r(&now, &tmv)) return v_str("");
    strftime(buf, sizeof(buf), "%Y-%m-%d %H:%M:%S", &tmv);
    return v_str(buf);
}

static Value b_timestamp(Rt *rt, int argc, Value *argv) {
    (void)rt;
    (void)argc;
    (void)argv;
    return v_int((long long)time(NULL));
}

static Value b_hour(Rt *rt, int argc, Value *argv) {
    (void)rt;
    (void)argc;
    (void)argv;
    time_t now = time(NULL);
    struct tm tmv;
    if (!localtime_r(&now, &tmv)) return v_int(0);
    return v_int(tmv.tm_hour);
}

static Value b_adddays(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *date = argc > 0 ? val_to_string(argv[0], &len) : NULL;
    long long days = arg_int(argc, argv, 1, 0);
    long long z = today_days();
    if (date && len) {
        long long y;
        int m, d;
        if (parse_date(date, &y, &m, &d))
            z = days_from_civil(y, (unsigned)m, (unsigned)d);
        else
            z = 0;
    }
    free(date);
    char buf[32];
    format_date(z + days, buf);
    return v_str(buf);
}

static Value b_datediff(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t alen = 0, blen = 0;
    char *a = arg_text(argc, argv, 0, &alen);
    char *b = arg_text(argc, argv, 1, &blen);
    long long ay;
    int am, ad;
    long long by;
    int bm, bd;
    long long av = 0, bv = 0;
    if (parse_date(a, &ay, &am, &ad))
        av = days_from_civil(ay, (unsigned)am, (unsigned)ad);
    if (parse_date(b, &by, &bm, &bd))
        bv = days_from_civil(by, (unsigned)bm, (unsigned)bd);
    free(a);
    free(b);
    return v_int(av - bv);
}

static Value b_weekday(Rt *rt, int argc, Value *argv) {
    (void)rt;
    static const char *names[] = {"周一", "周二", "周三", "周四",
                                  "周五", "周六", "周日"};
    size_t len = 0;
    char *date = argc > 0 ? val_to_string(argv[0], &len) : NULL;
    long long z = today_days();
    if (date && len) {
        long long y;
        int m, d;
        if (parse_date(date, &y, &m, &d))
            z = days_from_civil(y, (unsigned)m, (unsigned)d);
        else
            z = 0;
    }
    free(date);
    long long idx = (z + 3) % 7;
    if (idx < 0) idx += 7;
    return v_str(names[idx]);
}

static Value b_monthday(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *date = arg_text(argc, argv, 0, &len);
    long long y;
    int m, d;
    if (parse_date(date, &y, &m, &d)) {
        char buf[64];
        snprintf(buf, sizeof(buf), "%d月%d日", m, d);
        free(date);
        return v_str(buf);
    }
    Value out = v_str_n(date, len);
    free(date);
    return out;
}

/* ----------------------------- 校验与输出 -------------------------------- */

static Value b_require(Rt *rt, int argc, Value *argv) {
    Value cond = arg_value(argc, argv, 0);
    if (val_truthy(cond)) return v_bool(1);
    size_t len = 0;
    char *msg = argc > 1 ? val_to_string(argv[1], &len) : NULL;
    rt_error(rt, 400, 0, "%s", msg ? msg : "条件未通过");
    free(msg);
    return v_nil();
}

static Value b_reject(Rt *rt, int argc, Value *argv) {
    size_t len = 0;
    char *msg = argc > 0 ? val_to_string(argv[0], &len) : NULL;
    long long code = argc > 1 ? arg_int(argc, argv, 1, 400) : 400;
    rt_error(rt, (int)code, 0, "%s", msg ? msg : "请求被拒绝");
    free(msg);
    return v_nil();
}

static Value b_escape(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t len = 0;
    char *text = arg_text(argc, argv, 0, &len);
    Buf b;
    buf_init(&b);
    for (size_t i = 0; i < len; i++) {
        switch (text[i]) {
        case '&': buf_puts(&b, "&amp;"); break;
        case '<': buf_puts(&b, "&lt;"); break;
        case '>': buf_puts(&b, "&gt;"); break;
        case '"': buf_puts(&b, "&quot;"); break;
        case '\'': buf_puts(&b, "&#39;"); break;
        default: buf_putc(&b, text[i]); break;
        }
    }
    free(text);
    size_t outlen = 0;
    char *out = buf_take(&b, &outlen);
    return v_str_take(out, outlen);
}

static Value b_copy(Rt *rt, int argc, Value *argv) {
    (void)rt;
    return val_deep_copy(arg_value(argc, argv, 0));
}

static Value b_type(Rt *rt, int argc, Value *argv) {
    (void)rt;
    switch (arg_value(argc, argv, 0).t) {
    case T_NIL: return v_str("空");
    case T_BOOL: return v_str("真值");
    case T_INT: return v_str("整数");
    case T_FLOAT: return v_str("小数");
    case T_STR: return v_str("文本");
    case T_LIST: return v_str("列表");
    case T_DICT: return v_str("对象");
    }
    return v_str("未知");
}

static Value b_print(Rt *rt, int argc, Value *argv) {
    (void)rt;
    for (int i = 0; i < argc; i++) {
        if (i) fputc(' ', stdout);
        size_t len = 0;
        char *s = val_to_string(argv[i], &len);
        fwrite(s, 1, len, stdout);
        free(s);
    }
    fputc('\n', stdout);
    fflush(stdout);
    return v_nil();
}

static Value b_show(Rt *rt, int argc, Value *argv) {
    (void)rt;
    for (int i = 0; i < argc; i++) {
        if (i) fputc(' ', stdout);
        size_t len = 0;
        char *s = val_to_repr(argv[i], &len);
        fwrite(s, 1, len, stdout);
        free(s);
    }
    fputc('\n', stdout);
    fflush(stdout);
    return v_nil();
}

static Value b_input(Rt *rt, int argc, Value *argv) {
    (void)rt;
    if (argc > 0) {
        size_t len = 0;
        char *prompt = val_to_string(argv[0], &len);
        fwrite(prompt, 1, len, stdout);
        free(prompt);
        fflush(stdout);
    }
    char *line = NULL;
    size_t cap = 0;
    ssize_t n = getline(&line, &cap, stdin);
    if (n < 0) {
        free(line);
        return v_str("");
    }
    while (n > 0 && (line[n - 1] == '\n' || line[n - 1] == '\r')) n--;
    Value out = v_str_n(line, (size_t)n);
    free(line);
    return out;
}

static char *read_whole_file(const char *path, size_t *outlen) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    Buf b;
    buf_init(&b);
    char tmp[8192];
    size_t n;
    while ((n = fread(tmp, 1, sizeof(tmp), f)) > 0)
        buf_put(&b, tmp, n);
    fclose(f);
    return buf_take(&b, outlen);
}

static int write_whole_file(const char *path, const char *data, size_t len,
                            int append) {
    FILE *f = fopen(path, append ? "ab" : "wb");
    if (!f) return 0;
    size_t wrote = fwrite(data, 1, len, f);
    int ok = wrote == len;
    if (fclose(f) != 0) ok = 0;
    return ok;
}

static Value b_readfile(Rt *rt, int argc, Value *argv) {
    size_t plen = 0;
    char *path = arg_text(argc, argv, 0, &plen);
    size_t len = 0;
    char *data = read_whole_file(path, &len);
    if (!data) {
        rt_error(rt, 500, 0, "无法读取文件：%s", path);
        free(path);
        return v_nil();
    }
    free(path);
    return v_str_take(data, len);
}

static Value b_writefile(Rt *rt, int argc, Value *argv) {
    size_t plen = 0, dlen = 0;
    char *path = arg_text(argc, argv, 0, &plen);
    char *data = arg_text(argc, argv, 1, &dlen);
    int ok = write_whole_file(path, data, dlen, 0);
    if (!ok) rt_error(rt, 500, 0, "无法写入文件：%s", path);
    free(path);
    free(data);
    return v_bool(ok);
}

static Value b_appendfile(Rt *rt, int argc, Value *argv) {
    size_t plen = 0, dlen = 0;
    char *path = arg_text(argc, argv, 0, &plen);
    char *data = arg_text(argc, argv, 1, &dlen);
    int ok = write_whole_file(path, data, dlen, 1);
    if (!ok) rt_error(rt, 500, 0, "无法写入文件：%s", path);
    free(path);
    free(data);
    return v_bool(ok);
}

static Value b_fileexists(Rt *rt, int argc, Value *argv) {
    (void)rt;
    size_t plen = 0;
    char *path = arg_text(argc, argv, 0, &plen);
    struct stat st;
    int ok = stat(path, &st) == 0;
    free(path);
    return v_bool(ok);
}

static int load_file_into(Rt *rt, const char *path, int execute_top);

static Value b_load(Rt *rt, int argc, Value *argv) {
    size_t plen = 0;
    char *path = arg_text(argc, argv, 0, &plen);
    int ok = load_file_into(rt, path, 1);
    free(path);
    return v_bool(ok);
}

static Value b_args(Rt *rt, int argc, Value *argv) {
    (void)argc;
    (void)argv;
    Value out = v_list_new();
    for (int i = 0; i < rt->nargs; i++)
        list_push(out, v_str(rt->args[i]));
    return out;
}

static Value b_exit(Rt *rt, int argc, Value *argv) {
    (void)rt;
    int code = (int)arg_int(argc, argv, 0, 0);
    exit(code);
    return v_nil();
}

/* ========================================================================== */
/* 内置函数表                                                                  */
/* ========================================================================== */

static const Builtin builtins[] = {
    {"文本", b_text}, {"teksti", b_text}, {"str", b_text},
    {"整数", b_int}, {"kokonaisluku", b_int}, {"int", b_int},
    {"小数", b_float}, {"desimaali", b_float}, {"float", b_float},
    {"数", b_number}, {"luku", b_number}, {"number", b_number},
    {"长度", b_len}, {"长", b_len}, {"pituus", b_len}, {"len", b_len},
    {"去空", b_trim}, {"trim", b_trim},
    {"小写", b_lower}, {"lower", b_lower},
    {"大写", b_upper}, {"upper", b_upper},
    {"替换", b_replace}, {"replace", b_replace},
    {"拆分", b_split}, {"split", b_split},
    {"拼接", b_join}, {"join", b_join},
    {"包含", b_contains}, {"contains", b_contains},
    {"开头", b_startswith}, {"startswith", b_startswith},
    {"结尾", b_endswith}, {"endswith", b_endswith},
    {"子串", b_substr}, {"substr", b_substr},
    {"取字", b_char}, {"char", b_char},
    {"重复", b_repeat}, {"repeat", b_repeat},
    {"补零", b_pad}, {"pad", b_pad},
    {"取", b_get}, {"get", b_get},
    {"键", b_keys}, {"keys", b_keys},
    {"值", b_values}, {"values", b_values},
    {"有", b_has}, {"has", b_has},
    {"加项", b_append}, {"append", b_append},
    {"合并", b_concat}, {"concat", b_concat},
    {"切片", b_slice}, {"slice", b_slice},
    {"排序", b_sort}, {"sort", b_sort},
    {"反转", b_reverse}, {"reverse", b_reverse},
    {"合计", b_sum}, {"sum", b_sum},
    {"均值", b_avg}, {"avg", b_avg},
    {"最大", b_max}, {"max", b_max},
    {"最小", b_min}, {"min", b_min},
    {"列值", b_pluck}, {"pluck", b_pluck},
    {"去重", b_unique}, {"unique", b_unique},
    {"序号", b_indexof}, {"indexof", b_indexof},
    {"随机整数", b_randomint}, {"randomint", b_randomint},
    {"随机取", b_pick}, {"pick", b_pick},
    {"洗牌", b_shuffle}, {"shuffle", b_shuffle},
    {"区间", b_range}, {"range", b_range},
    {"绝对值", b_abs}, {"abs", b_abs},
    {"舍入", b_round}, {"round", b_round},
    {"上限", b_ceil}, {"ceil", b_ceil},
    {"下限", b_floor}, {"floor", b_floor},
    {"分钟", b_minutes}, {"minutes", b_minutes},
    {"时长", b_duration}, {"duration", b_duration},
    {"今天", b_today}, {"tanaan", b_today},
    {"此刻", b_now}, {"now", b_now},
    {"时间戳", b_timestamp}, {"timestamp", b_timestamp},
    {"小时", b_hour}, {"hour", b_hour},
    {"加天", b_adddays}, {"adddays", b_adddays},
    {"日期差", b_datediff}, {"datediff", b_datediff},
    {"星期", b_weekday}, {"weekday", b_weekday},
    {"月日", b_monthday}, {"monthday", b_monthday},
    {"要求", b_require}, {"require", b_require},
    {"拒绝", b_reject}, {"reject", b_reject},
    {"安全文本", b_escape}, {"escape", b_escape},
    {"复制", b_copy}, {"copy", b_copy},
    {"类型", b_type}, {"type", b_type},
    {"打印", b_print}, {"输出", b_print}, {"print", b_print},
    {"显示", b_show}, {"show", b_show},
    {"读入", b_input}, {"input", b_input},
    {"读文件", b_readfile}, {"readfile", b_readfile},
    {"写文件", b_writefile}, {"writefile", b_writefile},
    {"追加文件", b_appendfile}, {"appendfile", b_appendfile},
    {"文件存在", b_fileexists}, {"fileexists", b_fileexists},
    {"载入", b_load}, {"load", b_load},
    {"命令行参数", b_args}, {"args", b_args},
    {"退出", b_exit}, {"exit", b_exit},
    {NULL, NULL}
};

static Value call_builtin(Rt *rt, const char *name, int argc, Value *argv) {
    for (size_t i = 0; builtins[i].name; i++) {
        if (!strcmp(builtins[i].name, name))
            return builtins[i].fn(rt, argc, argv);
    }
    rt_error(rt, 500, 0, "函数不存在：%s", name);
    return v_nil();
}

/* ========================================================================== */
/* 装载、错误与命令行                                                          */
/* ========================================================================== */

static int load_file_into(Rt *rt, const char *path, int execute_top) {
    size_t len = 0;
    char *src = read_whole_file(path, &len);
    if (!src) {
        rt_error(rt, 500, 0, "无法读取文件：%s", path);
        return 0;
    }
    Err e;
    memset(&e, 0, sizeof(e));
    Program *prog = parse_program(src, len, &e);
    free(src);
    if (!prog) {
        rt->err = e;
        return 0;
    }
    int saved = rt->loading_file;
    rt->loading_file = 1;
    int ok = exec_program(rt, prog, execute_top ? 0 : 0);
    rt->loading_file = saved;
    return ok && !rt->err.error;
}

static void print_err(const Err *e) {
    if (!e->error) return;
    if (e->code) {
        if (e->line > 0)
            fprintf(stderr, "[运行错误 %d] 第 %d 行：%s\n", e->code, e->line,
                    e->msg);
        else
            fprintf(stderr, "[运行错误 %d] %s\n", e->code, e->msg);
    } else {
        fprintf(stderr, "[解析错误] 第 %d 行第 %d 列：%s\n", e->line,
                e->column, e->msg);
    }
}

static int run_source(Rt *rt, const char *src, size_t len, int echo) {
    Err e;
    memset(&e, 0, sizeof(e));
    Program *prog = parse_program(src, len, &e);
    if (!prog) {
        print_err(&e);
        return 0;
    }
    int ok = exec_program(rt, prog, echo);
    if (!ok) print_err(&rt->err);
    return ok;
}

static char *read_all_stdin(size_t *len) {
    Buf b;
    buf_init(&b);
    char tmp[8192];
    size_t n;
    while ((n = fread(tmp, 1, sizeof(tmp), stdin)) > 0)
        buf_put(&b, tmp, n);
    return buf_take(&b, len);
}

static char *trim_copy(const char *s) {
    while (*s && isspace((unsigned char)*s)) s++;
    size_t n = strlen(s);
    while (n > 0 && isspace((unsigned char)s[n - 1])) n--;
    return xstrndup(s, n);
}

static void repl_print_vars(Rt *rt) {
    for (Binding *b = rt->global->head; b; b = b->next) {
        size_t len = 0;
        char *r = val_to_repr(b->val, &len);
        printf("%s = %.*s\n", b->name, (int)len, r);
        free(r);
    }
}

static void repl_print_units(Rt *rt) {
    for (size_t i = 0; i < rt->niface; i++) {
        Unit *u = rt->ifaces[i];
        printf("接口 %s", u->name);
        if (u->nparams) {
            printf(" ⟨");
            for (size_t j = 0; j < u->nparams; j++)
                printf("%s%s", j ? "; " : "", u->params[j]);
            printf("⟩");
        }
        printf("\n");
    }
    for (size_t i = 0; i < rt->nfunc; i++) {
        Unit *u = rt->funcs[i];
        printf("法则 %s", u->name);
        if (u->nparams) {
            printf(" ⟨");
            for (size_t j = 0; j < u->nparams; j++)
                printf("%s%s", j ? "; " : "", u->params[j]);
            printf("⟩");
        }
        printf("\n");
    }
}

static void repl_help(void) {
    puts("Sisu C 解释器交互命令：");
    puts("  :help            显示本帮助");
    puts("  :quit / :q       退出");
    puts("  :load 文件.sisu  装载并执行一个 Sisu 文件");
    puts("  :funcs           列出已定义的法则与接口");
    puts("  :vars            列出全局变量");
    puts("  :reset           清空全局变量与单元定义");
    puts("  :clear           清屏");
    puts("  :cancel          放弃当前多行输入");
    puts("");
    puts("直接输入 Sisu 语句即可。语句块以 . 结束，例如：");
    puts("  若 1 < 2");
    puts("      打印⟨\"对\"⟩");
    puts("  .");
    puts("");
    puts("也可以用 法则 定义函数：");
    puts("  法则 平方 ⟨x⟩");
    puts("      返回 x * x");
    puts("  .");
    puts("  平方⟨9⟩");
}

/* 返回 1 表示已处理。 */
static int repl_command(Rt *rt, const char *raw, int *quit) {
    char *line = trim_copy(raw);
    if (line[0] != ':') {
        free(line);
        return 0;
    }
    char *cmd = line;
    char *rest = cmd + 1;
    while (*rest && !isspace((unsigned char)*rest)) rest++;
    if (*rest) *rest++ = '\0';
    while (*rest && isspace((unsigned char)*rest)) rest++;

    if (!strcmp(cmd, ":quit") || !strcmp(cmd, ":q") ||
        !strcmp(cmd, ":exit")) {
        *quit = 1;
    } else if (!strcmp(cmd, ":help") || !strcmp(cmd, ":h")) {
        repl_help();
    } else if (!strcmp(cmd, ":load")) {
        if (!*rest) {
            puts("用法：:load 文件.sisu");
        } else {
            char *path = trim_copy(rest);
            if (load_file_into(rt, path, 1))
                printf("已装载 %s\n", path);
            else
                print_err(&rt->err);
            free(path);
        }
    } else if (!strcmp(cmd, ":funcs")) {
        repl_print_units(rt);
    } else if (!strcmp(cmd, ":vars")) {
        repl_print_vars(rt);
    } else if (!strcmp(cmd, ":reset")) {
        rt->global = env_new(NULL);
        rt->nfunc = 0;
        rt->niface = 0;
        memset(&rt->err, 0, sizeof(rt->err));
        puts("已重置");
    } else if (!strcmp(cmd, ":clear")) {
        if (isatty(STDOUT_FILENO)) fputs("\033[2J\033[H", stdout);
    } else if (!strcmp(cmd, ":cancel")) {
        puts("已取消");
    } else {
        printf("未知命令：%s（输入 :help 查看帮助）\n", cmd);
    }
    free(line);
    return 1;
}

static void repl(Rt *rt) {
    printf("Sisu C 解释器 1.0.0\n");
    printf("输入 :help 查看命令，:quit 退出。\n\n");

    Buf buf;
    buf_init(&buf);
    char *line = NULL;
    size_t cap = 0;
    int quit = 0;
    int lines = 0;

    while (!quit) {
        int interactive = isatty(STDIN_FILENO);
        if (interactive)
            fputs(buf.len ? "...   " : "sisu> ", stdout);
        fflush(stdout);
        ssize_t n = getline(&line, &cap, stdin);
        if (n < 0) {
            if (interactive) fputc('\n', stdout);
            break;
        }
        {
            char *t = trim_copy(line);
            if (buf.len == 0 && !*t) {
                free(t);
                continue;
            }
            if (t[0] == ':') {
                if (buf.len == 0) {
                    repl_command(rt, t, &quit);
                    free(t);
                    continue;
                }
                if (!strcmp(t, ":cancel") || !strcmp(t, ":quit") ||
                    !strcmp(t, ":q")) {
                    if (!strcmp(t, ":cancel")) {
                        buf.len = 0;
                        lines = 0;
                        puts("已取消当前输入");
                    } else {
                        quit = 1;
                    }
                    free(t);
                    continue;
                }
                puts("当前输入尚未结束；先输入 :cancel 取消，或继续写完。");
                free(t);
                continue;
            }
            free(t);
        }
        buf_put(&buf, line, (size_t)n);
        lines++;

        Err e;
        memset(&e, 0, sizeof(e));
        Program *prog = parse_program(buf.s, buf.len, &e);
        if (!prog) {
            if (e.hit_eof && buf.len < 2 * 1024 * 1024 && lines < 500) {
                continue; /* 等待后续行 */
            }
            print_err(&e);
            buf.len = 0;
            lines = 0;
            continue;
        }

        if (prog->nunits) {
            for (size_t i = 0; i < prog->nunits; i++) {
                Unit *u = prog->units[i];
                printf("%s %s 已定义\n",
                       u->kind == U_INTERFACE ? "接口" : "法则", u->name);
            }
        }
        exec_program(rt, prog, 1);
        if (rt->err.error) print_err(&rt->err);
        memset(&rt->err, 0, sizeof(rt->err));
        buf.len = 0;
        lines = 0;
    }
    free(line);
    buf_free(&buf);
}

static void print_usage(const char *argv0) {
    printf("Sisu C 解释器 1.0.0\n\n");
    printf("用法：%s [选项] [文件.sisu] [参数...]\n\n", argv0);
    puts("选项：");
    puts("  -e, --eval 代码       执行一段代码后退出");
    puts("  -c, --call 名称       装载文件后调用指定接口");
    puts("  -q, --quiet           少输出");
    puts("  -i, --interactive     强制进入交互式 REPL");
    puts("      --check           只做语法检查");
    puts("  -h, --help            显示帮助");
    puts("  -v, --version         显示版本");
    puts("");
    puts("没有文件时，若标准输入是终端则进入交互式 REPL；");
    puts("否则从标准输入读取脚本执行。");
}

static int file_exists(const char *path) {
    struct stat st;
    return stat(path, &st) == 0 && S_ISREG(st.st_mode);
}

static int maybe_relaunch_from_app(int argc, char **argv) {
    for (int i = 1; i < argc; i++)
        if (strncmp(argv[i], "-psn_", 5) != 0) return 0;
    if (!strstr(argv[0], ".app/Contents/MacOS/")) return 0;
    if (isatty(STDIN_FILENO)) return 0;
    if (getenv("SISU_NO_RELAUNCH")) return 0;
    char resolved[PATH_MAX];
    const char *path = realpath(argv[0], resolved) ? resolved : argv[0];
    if (getenv("SISU_RELAUNCH_DRY_RUN")) {
        printf("[dry-run] /usr/bin/open -a Terminal %s\n", path);
        return 1;
    }
    pid_t pid = fork();
    if (pid == 0) {
        execl("/usr/bin/open", "open", "-a", "Terminal", path, (char *)NULL);
        _exit(127);
    }
    return 1;
}

int main(int argc, char **argv) {
    if (maybe_relaunch_from_app(argc, argv)) return 0;

    const char *eval_code = NULL;
    const char *call_name = NULL;
    const char *file = NULL;
    int check_only = 0;
    int quiet = 0;
    int force_interactive = 0;
    int i = 1;
    for (; i < argc; i++) {
        const char *a = argv[i];
        if (!strncmp(a, "-psn_", 5)) continue;
        if (!strcmp(a, "-h") || !strcmp(a, "--help")) {
            print_usage(argv[0]);
            return 0;
        }
        if (!strcmp(a, "-v") || !strcmp(a, "--version")) {
            puts("Sisu C 解释器 1.0.0");
            return 0;
        }
        if (!strcmp(a, "-e") || !strcmp(a, "--eval")) {
            if (++i >= argc) {
                fputs("sisu: --eval 缺少代码\n", stderr);
                return 2;
            }
            eval_code = argv[i];
            continue;
        }
        if (!strcmp(a, "-c") || !strcmp(a, "--call")) {
            if (++i >= argc) {
                fputs("sisu: --call 缺少接口名\n", stderr);
                return 2;
            }
            call_name = argv[i];
            continue;
        }
        if (!strcmp(a, "-q") || !strcmp(a, "--quiet")) {
            quiet = 1;
            continue;
        }
        if (!strcmp(a, "-i") || !strcmp(a, "--interactive")) {
            force_interactive = 1;
            continue;
        }
        if (!strcmp(a, "--check")) {
            check_only = 1;
            continue;
        }
        if (!strcmp(a, "--")) {
            i++;
            if (i < argc) {
                file = argv[i];
                i++;
            }
            break;
        }
        if (a[0] == '-' && a[1]) {
            fprintf(stderr, "sisu: 未知选项 %s\n", a);
            return 2;
        }
        if (!file) {
            file = a;
            continue;
        }
        break;
    }

    Rt rt;
    memset(&rt, 0, sizeof(rt));
    rt.global = env_new(NULL);
    rt.args = argv + i;
    rt.nargs = argc - i;
    srand((unsigned)time(NULL) ^ (unsigned)getpid());

    if (file && !file_exists(file)) {
        fprintf(stderr, "sisu: 找不到文件 %s\n", file);
        return 1;
    }

    if (check_only) {
        if (!file) {
            fputs("sisu: --check 需要文件\n", stderr);
            return 2;
        }
        size_t len = 0;
        char *src = read_whole_file(file, &len);
        if (!src) {
            fprintf(stderr, "sisu: 无法读取 %s\n", file);
            return 1;
        }
        Err e;
        memset(&e, 0, sizeof(e));
        Program *prog = parse_program(src, len, &e);
        free(src);
        if (!prog) {
            print_err(&e);
            return 1;
        }
        printf("%s：语法正确，%zu 个单元\n", file, prog->nunits);
        return 0;
    }

    if (eval_code) {
        int ok = run_source(&rt, eval_code, strlen(eval_code), 0);
        return ok ? 0 : 1;
    }

    if (file) {
        size_t len = 0;
        char *src = read_whole_file(file, &len);
        if (!src) {
            fprintf(stderr, "sisu: 无法读取 %s\n", file);
            return 1;
        }
        Err e;
        memset(&e, 0, sizeof(e));
        Program *prog = parse_program(src, len, &e);
        free(src);
        if (!prog) {
            print_err(&e);
            return 1;
        }
        rt.loading_file = 1;
        int ok = exec_program(&rt, prog, 0);
        rt.loading_file = 0;
        if (!ok) {
            print_err(&rt.err);
            return 1;
        }
        if (call_name) {
            Unit *u = unit_find(rt.ifaces, rt.niface, call_name);
            if (!u) {
                fprintf(stderr, "sisu: 接口不存在：%s\n", call_name);
                return 1;
            }
            Value empty = v_dict_new();
            Value out = call_unit_impl(&rt, u, 1, &empty);
            val_release(empty);
            if (rt.err.error) {
                print_err(&rt.err);
                return 1;
            }
            if (out.t != T_NIL) {
                size_t outlen = 0;
                char *repr = val_to_repr(out, &outlen);
                printf("%.*s\n", (int)outlen, repr);
                free(repr);
            }
            val_release(out);
        } else {
            Unit *main_unit = unit_find(rt.ifaces, rt.niface, "main");
            if (!main_unit) main_unit = unit_find(rt.ifaces, rt.niface, "pääohjelma");
            if (main_unit && main_unit->nparams == 0) {
                Value out = call_unit_impl(&rt, main_unit, 0, NULL);
                if (rt.err.error) {
                    print_err(&rt.err);
                    return 1;
                }
                if (out.t != T_NIL && !quiet) {
                    size_t outlen = 0;
                    char *repr = val_to_repr(out, &outlen);
                    printf("%.*s\n", (int)outlen, repr);
                    free(repr);
                }
                val_release(out);
            }
        }
        return 0;
    }

    if (force_interactive || isatty(STDIN_FILENO)) {
        repl(&rt);
        return 0;
    }

    size_t len = 0;
    char *src = read_all_stdin(&len);
    int ok = run_source(&rt, src, len, 0);
    free(src);
    return ok ? 0 : 1;
}
