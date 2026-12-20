/*
 * pch.h for building Emu48's core files without Windows, as the reference
 * for the Rust port (see reference.c). Only what those files use.
 */
#ifndef REFERENCE_PCH_H
#define REFERENCE_PCH_H

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef uint8_t BYTE;
typedef uint16_t WORD;
typedef uint32_t DWORD;
typedef int BOOL;
typedef unsigned int UINT;
typedef int INT;
typedef int16_t SHORT;
typedef char CHAR;
typedef char TCHAR;
typedef long LONG;
typedef uint64_t ULONGLONG;
typedef BYTE *LPBYTE;
typedef const void *LPCVOID;
typedef void VOID;
typedef void *HANDLE;
typedef const char *LPCTSTR;
typedef char *LPTSTR;
typedef int CRITICAL_SECTION;

typedef union {
	struct {
		DWORD LowPart;
		LONG HighPart;
	};
	int64_t QuadPart;
} LARGE_INTEGER;

#define TRUE 1
#define FALSE 0
#define CONST const
#define MAX_PATH 260
#define __inline inline
#define _T(x) x
/* Emu48's release build: no assertions (invalid opcodes assert in debug) */
#define _ASSERT(x) ((void)0)
#define VERIFY(f) ((void)(f))
#define ARRAYSIZEOF(a) (sizeof(a) / sizeof((a)[0]))
#define ZeroMemory(p, n) memset((p), 0, (n))
#define EnterCriticalSection(x) ((void)0)
#define LeaveCriticalSection(x) ((void)0)
#define OutputDebugString(x) ((void)0)
#define wsprintf sprintf

/* the virtual time of reference.c instead of the computer's clock */
BOOL QueryPerformanceCounter(LARGE_INTEGER *p);



/* Windows events and sleeping: the reference is single-threaded */
#define SetEvent(h) ((void)0)
#define Sleep(ms) ((void)0)
extern HANDLE hEventShutdn;
#endif
