# Sisu 解释器（C11）
#
# make          编译发布版，并刷新 macOS 应用包
# make debug    编译带调试信息的版本
# make check    语法检查并运行测试脚本
# make clean    删除生成物

CC      ?= cc
CFLAGS  ?= -std=c11 -O2 -Wall -Wextra
LDLIBS  ?= -lm

OUT     := ../可执行程序
BIN     := $(OUT)/sisu
DBG     := $(OUT)/sisu-debug
APP     := $(OUT)/Sisu 解释器.app

.PHONY: all debug app check clean

all: $(BIN) app

$(BIN): sisu.c
	mkdir -p "$(OUT)"
	$(CC) $(CFLAGS) -o "$@" $< $(LDLIBS)

debug: sisu.c
	mkdir -p "$(OUT)"
	$(CC) $(CFLAGS) -g -O0 -o "$(DBG)" $< $(LDLIBS)

app: $(BIN) Info.plist
	rm -rf "$(APP)"
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources"
	cp "$(BIN)" "$(APP)/Contents/MacOS/sisu"
	cp Info.plist "$(APP)/Contents/Info.plist"

check: $(BIN)
	"$(BIN)" --check "../../测试/基础语法.sisu"
	"$(BIN)" --check "../../测试/表达式与集合.sisu"
	"$(BIN)" --check "../../测试/控制流.sisu"
	"$(BIN)" --check "../../测试/接口与命令行.sisu"
	"$(BIN)" "../../测试/基础语法.sisu"
	"$(BIN)" "../../测试/表达式与集合.sisu"
	"$(BIN)" "../../测试/控制流.sisu"
	"$(BIN)" "../../测试/接口与命令行.sisu"

clean:
	rm -f "$(BIN)" "$(DBG)"
	rm -rf "$(APP)"
