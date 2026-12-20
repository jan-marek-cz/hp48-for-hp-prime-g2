/*
 * Emu48.h for the reference build: the declarations the copied Emu48 files
 * use, from Emu48's Emu48.h (Copyright (C) 1995 Sebastien Carlier).
 */
#include "types.h"

#define PORT1_PRESENT	((cCurrentRomType=='S')?P1C:P2C)
#define PORT1_WRITE		((cCurrentRomType=='S')?P1W:P2W)
#define PORT2_PRESENT	((cCurrentRomType=='S')?P2C:P1C)
#define PORT2_WRITE		((cCurrentRomType=='S')?P2W:P1W)

#define DISP_POINTER	0x01
#define DISP_MAIN		0x02
#define DISP_MENUE		0x04

enum MMUMAP { M_IO, M_ROM, M_RAM, M_P1, M_P2, M_BS };

static __inline WORD UpCRC(WORD wCRC, BYTE nib) { return (wCRC >> 4) ^ (((wCRC ^ nib) & 0xf) * 0x1081); }

#define isModelApple(c) ((c) == 'Q' || (c) == '2' || (c) == 'P')

extern LARGE_INTEGER lFreq;
extern LARGE_INTEGER lAppStart;
extern BOOL bGrayscale;
extern CHIPSET Chipset;
extern BYTE cCurrentRomType;
extern UINT nCurrentClass;
extern LPBYTE Port0, Port1, Port2;
extern LPBYTE pbyRom;
extern DWORD dwRomSize;
extern LPBYTE pbyPort2;
extern BOOL bPort2Writeable;
extern DWORD dwPort2Size;
extern DWORD dwPort2Mask;
extern BOOL bInterrupt;
extern UINT nOpcSlow;
extern DWORD dwT2Cycles;
extern CRITICAL_SECTION csIOLock, csKeyLock, csSlowLock, csT1Lock, csT2Lock, csTxdLock, csRecvLock, csLcdLock;
extern TCHAR szSerialWire[16], szSerialIr[16];

/* mops.c */
extern BYTE disp;
extern LPBYTE RMap[256];
extern LPBYTE WMap[256];
extern VOID Map(BYTE a, BYTE b);
extern VOID RomSwitch(DWORD adr);
extern VOID Config(VOID);
extern VOID Uncnfg(VOID);
extern VOID Reset(VOID);
extern VOID C_Eq_Id(VOID);
extern enum MMUMAP MapData(DWORD d);
extern VOID CpuReset(VOID);
extern VOID Npeek(BYTE *a, DWORD d, UINT s);
extern VOID Nread(BYTE *a, DWORD d, UINT s);
extern VOID Nwrite(BYTE *a, DWORD d, UINT s);
extern VOID IOBit(DWORD d, BYTE b, BOOL s);
extern VOID ReadIO(BYTE *a, DWORD b, DWORD s, BOOL bUpdate);
extern VOID WriteIO(BYTE *a, DWORD b, DWORD s);

/* keyboard.c */
extern VOID ScanKeyboard(BOOL bActive, BOOL bReset);
extern VOID KeyboardEvent(BOOL bPress, UINT out, UINT in);

/* engine.c, timer.c, display.c, serial.c and the rest: reference.c */
extern VOID UpdateKdnBit(VOID);
extern VOID InitAdjustSpeed(VOID);
extern VOID AdjKeySpeed(VOID);
extern VOID CheckSerial(VOID);
extern BYTE ReadT1(VOID);
extern VOID SetT1(BYTE byValue);
extern DWORD ReadT2(VOID);
extern VOID SetT2(DWORD dwValue);
extern VOID StartTimers(VOID);
extern VOID StopTimers(VOID);
extern BYTE (*GetLineCounter)(VOID);
extern VOID (*StartDisplay)(BYTE byInitial);
extern VOID (*StopDisplay)(VOID);
extern VOID UpdateContrast(BYTE byContrast);
extern VOID UpdateDisplayPointers(VOID);
extern VOID WriteToMainDisplay(LPBYTE a, DWORD d, UINT s);
extern VOID WriteToMenuDisplay(LPBYTE a, DWORD d, UINT s);
extern VOID UpdateAnnunciators(DWORD dwUpdateMask);
extern BOOL CommOpen(LPTSTR strWirePort, LPTSTR strIrPort);
extern VOID CommSetBaud(VOID);
extern BOOL UpdateUSRQ(VOID);
extern VOID CommTxBRK(VOID);
extern VOID CommTransmit(VOID);
extern VOID CommReceive(VOID);
extern VOID SoundOut(CHIPSET *w, WORD wOut);
extern VOID IrPrinter(BYTE c);
extern VOID GetBatteryState(BOOL *pbLBI, BOOL *pbVLBI);
extern VOID KeyMacroRecord(BOOL bPress, UINT out, UINT in);
extern UINT nState;
#define SM_RUN 0
