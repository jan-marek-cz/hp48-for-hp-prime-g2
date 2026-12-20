/*
 * The reference for the Rust port: Emu48's own CPU, memory controller, I/O
 * and keyboard code (emu48/, unchanged), with the parts Emu48 runs on
 * Windows replaced the way the Rust port replaces them: the timers, the
 * display's line counter and the serial port run on the same virtual time,
 * and the engine loop is the same state machine. The tests compare the
 * Rust port's state with this one after every step.
 *
 * Emu48: Copyright (C) 1995 Sebastien Carlier and, from 1998 on, Christoph
 * Gießelink. GPL-2.0-or-later, as this file.
 */
#include <stddef.h>
#include "pch.h"
#include "Emu48.h"
#include "Opcodes.h"
#include "apple.h"
#include "ops.h"
#include "io.h"

VOID EvalOpcode(LPBYTE I);					// fetch.c

#define INTERRUPT ((void)(Chipset.SoftInt=TRUE,bInterrupt=TRUE))

#define TIME_PER_SECOND (123ULL * 16384)
#define T2_CYCLES 123
#define TICK (2ULL * T2_CYCLES)
#define T1_PERIOD 512

// ---- Emu48's globals (Emu48.c, engine.c, files.c ...) ----

CHIPSET Chipset;
BOOL bInterrupt = FALSE;
BYTE cCurrentRomType = 'G';					// HP48GX
UINT nCurrentClass = 48;
LPBYTE Port0 = NULL, Port1 = NULL, Port2 = NULL;
LPBYTE pbyRom = NULL;
DWORD dwRomSize = 0;
LPBYTE pbyPort2 = NULL;						// no card in port 2
BOOL bPort2Writeable = FALSE;
DWORD dwPort2Size = 0;
DWORD dwPort2Mask = 0;
UINT nOpcSlow = 0;
DWORD dwT2Cycles = T2_CYCLES;
CRITICAL_SECTION csIOLock, csKeyLock, csSlowLock, csT1Lock, csT2Lock, csTxdLock, csRecvLock, csLcdLock;
TCHAR szSerialWire[16] = "", szSerialIr[16] = "";
LARGE_INTEGER lFreq = { .QuadPart = TIME_PER_SECOND };
LARGE_INTEGER lAppStart = { .QuadPart = 0 };
BOOL bGrayscale = TRUE;						// no UpdateDisplay in Nwrite: the display is not emulated here
UINT nState = SM_RUN;
HANDLE hEventShutdn = NULL;

// ---- virtual time ----

static ULONGLONG qwTime = 0;				// in TIME_PER_SECOND units
static ULONGLONG qwTimeFrac = 0;			// cycles not yet turned into time
static ULONGLONG qwNextTick = TICK;
static ULONGLONG qwSpeed = 1;
static BOOL bSleeping = FALSE;				// waits in WaitForSingleObject(hEventShutdn)
static DWORD dwBeeperToggles = 0;

BOOL QueryPerformanceCounter(LARGE_INTEGER *p)
{
	p->QuadPart = (int64_t) qwTime;
	return TRUE;
}

// ---- timer.c on virtual time (as timers.rs) ----

static BOOL bStarted = FALSE;
static BOOL bNINT2T1 = FALSE;
static BOOL bNINT2T2 = FALSE;
static DWORD dwT1Divider = T1_PERIOD;

static VOID CheckT1(BYTE nT1)				// timer.c, unchanged
{
	// implementation of TSRQ
	bNINT2T1 = (Chipset.IORam[TIMER1_CTRL]&INTR) != 0 && (nT1&8) != 0;
	IOBit(SRQ1,TSRQ,bNINT2T1 || bNINT2T2);

	if ((nT1&8) == 0)						// timer1 MSB not set
	{
		Chipset.IORam[TIMER1_CTRL] &= ~SRQ;	// clear SRQ bit
		return;
	}

	_ASSERT((nT1&8) != 0);					// timer1 MSB set

	// timer MSB and INT or WAKE bit is set
	if ((Chipset.IORam[TIMER1_CTRL]&(WKE|INTR)) != 0)
		Chipset.IORam[TIMER1_CTRL] |= SRQ;	// set SRQ
	// cpu not sleeping and T1 -> Interrupt
	if (   (!Chipset.Shutdn || (Chipset.IORam[TIMER1_CTRL]&WKE))
		&& (Chipset.IORam[TIMER1_CTRL]&INTR))
	{
		Chipset.SoftInt = TRUE;
		bInterrupt = TRUE;
	}
	// cpu sleeping and T1 -> Wake Up
	if (Chipset.Shutdn && (Chipset.IORam[TIMER1_CTRL]&WKE))
	{
		Chipset.IORam[TIMER1_CTRL] &= ~WKE;	// clear WKE bit
		Chipset.bShutdnWake = TRUE;			// wake up from SHUTDN mode
		SetEvent(hEventShutdn);				// wake up emulation thread
	}
	return;
}

static VOID CheckT2(DWORD dwT2)				// timer.c, unchanged
{
	// implementation of TSRQ
	bNINT2T2 = (Chipset.IORam[TIMER2_CTRL]&INTR) != 0 && (dwT2&0x80000000) != 0;
	IOBit(SRQ1,TSRQ,bNINT2T1 || bNINT2T2);

	if ((dwT2&0x80000000) == 0)				// timer2 MSB not set
	{
		Chipset.IORam[TIMER2_CTRL] &= ~SRQ;	// clear SRQ bit
		return;
	}

	_ASSERT((dwT2&0x80000000) != 0);		// timer2 MSB set

	// timer MSB and INT or WAKE bit is set
	if ((Chipset.IORam[TIMER2_CTRL]&(WKE|INTR)) != 0)
		Chipset.IORam[TIMER2_CTRL] |= SRQ;	// set SRQ
	// cpu not sleeping and T2 -> Interrupt
	if (   (!Chipset.Shutdn || (Chipset.IORam[TIMER2_CTRL]&WKE))
		&& (Chipset.IORam[TIMER2_CTRL]&INTR))
	{
		Chipset.SoftInt = TRUE;
		bInterrupt = TRUE;
	}
	// cpu sleeping and T2 -> Wake Up
	if (Chipset.Shutdn && (Chipset.IORam[TIMER2_CTRL]&WKE))
	{
		Chipset.IORam[TIMER2_CTRL] &= ~WKE;	// clear WKE bit
		Chipset.bShutdnWake = TRUE;			// wake up from SHUTDN mode
		SetEvent(hEventShutdn);				// wake up emulation thread
	}
	return;
}

static VOID TimerTick(VOID)					// one 8192 Hz tick
{
	DWORD dwOld;
	if (!bStarted) return;
	dwOld = Chipset.t2;
	Chipset.t2 = Chipset.t2 - 1;
	if (dwOld == 0)							// timer2 overrun
		CheckT2(Chipset.t2);
	if (--dwT1Divider == 0)
	{
		dwT1Divider = T1_PERIOD;
		Chipset.t1 = (Chipset.t1 - 1) & 0xF; // decrement timer value
		CheckT1(Chipset.t1);
	}
}

VOID StartTimers(VOID)
{
	if (bStarted) return;					// timer running
	if (Chipset.IORam[TIMER2_CTRL]&RUN)		// start timer1 and timer2 ?
	{
		bStarted = TRUE;
		// initialisation of NINT2 lines
		bNINT2T1 = (Chipset.IORam[TIMER1_CTRL]&INTR) != 0 && (Chipset.t1 & 8) != 0;
		bNINT2T2 = (Chipset.IORam[TIMER2_CTRL]&INTR) != 0 && (Chipset.t2 & 0x80000000) != 0;
		CheckT1(Chipset.t1);				// check for timer1 interrupts
		CheckT2(Chipset.t2);				// check for timer2 interrupts
		dwT1Divider = T1_PERIOD;			// set timer1 with given period
	}
}

VOID StopTimers(VOID)
{
	bStarted = FALSE;
}

DWORD ReadT2(VOID)
{
	DWORD dwT2 = Chipset.t2;
	CheckT2(dwT2);							// update timer2 control bits
	return dwT2;
}

VOID SetT2(DWORD dwValue)
{
	Chipset.t2 = dwValue;					// set new value
	CheckT2(Chipset.t2);					// test timer2 control bits
}

BYTE ReadT1(VOID)
{
	BYTE nT1 = Chipset.t1;
	CheckT1(nT1);							// update timer1 control bits
	return nT1;
}

VOID SetT1(BYTE byValue)
{
	if (Chipset.t1 == byValue) return;		// same value doesn't restart timer period
	Chipset.t1 = byValue;					// set new timer1 value
	CheckT1(Chipset.t1);					// test timer1 control bits
	if (bStarted)							// restart timer1 to get full period of frequency
		dwT1Divider = T1_PERIOD;
}

// ---- display.c: the line counter in BW mode, unchanged ----

static BYTE byVblRef = 0;					// VBL stop reference

static BYTE F4096Hz(VOID)					// get a 6 bit 4096Hz down counter value
{
	LARGE_INTEGER lLC;

	QueryPerformanceCounter(&lLC);			// get counter value

	// calculate 4096 Hz frequency down counter value
	return -(BYTE)(((lLC.QuadPart - lAppStart.QuadPart) << 12) / lFreq.QuadPart) & 0x3F;
}

static BYTE GetLineCounterBW(VOID)			// get line counter value
{
	_ASSERT(byVblRef < 0x40);
	return (0x40 + F4096Hz() - byVblRef) & 0x3F;
}

static VOID StartDisplayBW(BYTE byInitial)
{
	// get positive VBL difference between now and stop time
	byVblRef = (0x40 + F4096Hz() - byInitial) & 0x3F;
	return;
}

static VOID StopDisplayBW(VOID)
{
	BYTE a[2];
	ReadIO(a,LINECOUNT,2,TRUE);				// update VBL at display off time
	return;
}

BYTE (*GetLineCounter)(VOID) = GetLineCounterBW;
VOID (*StartDisplay)(BYTE byInitial) = StartDisplayBW;
VOID (*StopDisplay)(VOID) = StopDisplayBW;

// the picture itself is not emulated here
VOID UpdateContrast(BYTE byContrast) { (void) byContrast; }
VOID UpdateDisplayPointers(VOID) {}
VOID WriteToMainDisplay(LPBYTE a, DWORD d, UINT s) { (void) a; (void) d; (void) s; }
VOID WriteToMenuDisplay(LPBYTE a, DWORD d, UINT s) { (void) a; (void) d; (void) s; }
VOID UpdateAnnunciators(DWORD dwUpdateMask) { (void) dwUpdateMask; }

// ---- serial.c with no port (hComm always NULL), else unchanged ----

#define NINT2ERBZ ((Chipset.IORam[IOC] & (SON | ERBZ)) == (SON | ERBZ) && (Chipset.IORam[RCS] & RBZ) != 0)
#define	NINT2ERBF ((Chipset.IORam[IOC] & (SON | ERBF)) == (SON | ERBF) && (Chipset.IORam[RCS] & RBF) != 0)
#define NINT2ETBE ((Chipset.IORam[IOC] & (SON | ETBE)) == (SON | ETBE) && (Chipset.IORam[TCS] & TBF) == 0)

#define NINT2USRQ (NINT2ERBZ || NINT2ERBF || NINT2ETBE)

static BYTE       tbr;
static BYTE       cBuffer[32];
static WORD       nRp;
static DWORD      dwBytesRead;

BOOL CommOpen(LPTSTR strWirePort,LPTSTR strIrPort)
{
	(void) strWirePort; (void) strIrPort;
	dwBytesRead = 0L;						// no bytes received
	return FALSE;							// no port
}

VOID CommSetBaud(VOID) {}

VOID CheckSerial(VOID)						// engine.c, with CommIsOpen() FALSE
{
	// COM port closed and serial on
	if ((Chipset.IORam[IOC] & SON) != 0)
	{
		CommOpen(szSerialWire,szSerialIr);	// open COM ports
	}
	return;
}

BOOL UpdateUSRQ(VOID)						// USRQ handling
{
	BOOL bUSRQ = NINT2USRQ;
	IOBit(SRQ1,USRQ,bUSRQ);					// update USRQ bit
	return bUSRQ;
}

VOID CommTxBRK(VOID)
{
	if (Chipset.IORam[TCS] & BRK)			// BRK condition
	{
		// TBF and TBZ bits of TCS are undefined

		if (Chipset.IORam[TCS] & LPB)		// is loopback bit set
		{
			dwBytesRead = nRp = 0;			// clear receive buffer
			cBuffer[dwBytesRead++] = 0;		// save character in receive buffer

			CommReceive();					// receive available byte
			IOBit(RCS,RER,TRUE);			// receiver error (no stop bit)
		}
	}
	return;
}

VOID CommTransmit(VOID)
{
	BOOL bTxChar = FALSE;

	if (   (Chipset.IORam[TCS] & TBZ) == 0	// transmitter not busy
		&& (Chipset.IORam[TCS] & TBF) != 0)	// transmit buffer full
	{
		tbr = (Chipset.IORam[TBR_MSB] << 4) | Chipset.IORam[TBR_LSB];

		IOBit(TCS,TBF,FALSE);				// clear transmit buffer full bit
		IOBit(TCS,TBZ,TRUE);				// set transmitter busy bit

		bTxChar = TRUE;
	}

	if (bTxChar)							// character to transmit
	{
		if (Chipset.IORam[TCS] & LPB)		// is loopback bit set
		{
			if (dwBytesRead == 0) nRp = 0;	// no character received, reset read pointer
			// (Emu48 writes past the buffer's end here; the port drops the byte)
			if (nRp+dwBytesRead < ARRAYSIZEOF(cBuffer))
			{
				cBuffer[nRp+dwBytesRead] = tbr;	// save character in receive buffer
				++dwBytesRead;
			}

			CommReceive();					// receive available byte
		}

		IOBit(TCS,TBZ,FALSE);				// clear transmitter busy bit
	}
	if (UpdateUSRQ())						// update USRQ bit
		INTERRUPT;
	return;
}

VOID CommReceive(VOID)
{
	if (!(Chipset.IORam[IOC] & SON))		// UART off
	{
		dwBytesRead = 0L;					// no bytes received
		return;
	}

	do
	{
		if (Chipset.IORam[RCS] & RBF)		// receive buffer full
			break;

		if (dwBytesRead == 0L)				// receive buffer empty
			break;

		Chipset.IORam[RBR_MSB] = (cBuffer[nRp] >> 4);
		Chipset.IORam[RBR_LSB] = (cBuffer[nRp] & 0x0f);
		++nRp;
		--dwBytesRead;

		Chipset.IORam[RCS] |= RBF;			// receive buffer full
		if (UpdateUSRQ())					// update USRQ bit
			INTERRUPT;
	}
	while (FALSE);
	return;
}

// ---- the rest Emu48's core files call ----

VOID UpdateKdnBit(VOID)						// engine.c, unchanged
{
	if (   Chipset.intk
		&& (Chipset.IORam[TIMER2_CTRL]&RUN) != 0
		&& (DWORD) (Chipset.cycles & 0xFFFFFFFF) - Chipset.dwKdnCycles > dwT2Cycles * 16)
		IOBit(SRQ2,KDN,Chipset.in != 0);
	return;
}

VOID InitAdjustSpeed(VOID) {}
VOID AdjKeySpeed(VOID) {}

VOID SoundOut(CHIPSET *w, WORD wOut)		// count the beeper's changes
{
	(void) w; (void) wOut;
	if (dwBeeperToggles != 0xFFFFFFFF) ++dwBeeperToggles;
}

VOID IrPrinter(BYTE c) { (void) c; }
VOID GetBatteryState(BOOL *pbLBI, BOOL *pbVLBI) { *pbLBI = FALSE; *pbVLBI = FALSE; }
VOID KeyMacroRecord(BOOL bPress, UINT out, UINT in) { (void) bPress; (void) out; (void) in; }
VOID FlashRead(BYTE *a, DWORD dwAddr, UINT s) { (void) a; (void) dwAddr; (void) s; }
VOID FlashWrite(BYTE *a, DWORD dwAddr, UINT s) { (void) a; (void) dwAddr; (void) s; }

// apple.c: only the ARM-based models (49g+, 50g, 48gII) reach these
VOID o80BExt(LPBYTE I) { (void) I; abort(); }
VOID o80B00(VOID) { abort(); }

// ---- the engine (lib.rs's step, after Emu48's WorkerThread) ----

static VOID Tick(VOID)
{
	qwNextTick += TICK;
	TimerTick();
}

static VOID PassCycles(ULONGLONG qwCycles)
{
	if (qwSpeed == 1)
	{
		qwTime += qwCycles;
	}
	else
	{
		ULONGLONG qwWhole;
		qwTimeFrac += qwCycles;
		qwWhole = qwTimeFrac / qwSpeed;
		qwTimeFrac -= qwWhole * qwSpeed;
		qwTime += qwWhole;
	}
	while (qwTime >= qwNextTick)
		Tick();
}

static VOID AfterWait(VOID)
{
	if (Chipset.Shutdn && Chipset.bShutdnWake) // waked up by timer, keyboard or serial
	{
		Chipset.bShutdnWake = FALSE;
		Chipset.Shutdn = FALSE;
	}
	if (Chipset.SoftInt)
	{
		Chipset.SoftInt = FALSE;
		if (Chipset.inte)
		{
			Chipset.inte = FALSE;
			rstkpush(Chipset.pc);
			Chipset.pc = 0xf;
		}
	}
}

void ref_step(void)
{
	if (bSleeping)
	{
		if (!Chipset.bShutdnWake)
		{
			qwTime = qwNextTick;
			qwTimeFrac = 0;
			Tick();
		}
		if (Chipset.bShutdnWake)
		{
			bSleeping = FALSE;
			AfterWait();
		}
		return;
	}
	if (!bInterrupt)
	{
		ULONGLONG qwBefore = Chipset.cycles;
		EvalOpcode(FASTPTR(Chipset.pc));	// execute opcode
		PassCycles(Chipset.cycles - qwBefore);
		if (!bInterrupt) return;
	}
	bInterrupt = FALSE;						// be sure to reenter opcode loop
	if (Chipset.Shutdn)
	{
		if (!Chipset.SoftInt)				// ignore SHUTDN on interrupt request
		{
			bSleeping = TRUE;				// WaitForSingleObject(hEventShutdn,INFINITE)
			return;
		}
		Chipset.bShutdnWake = TRUE;			// waked by interrupt
	}
	AfterWait();
}

// WorkerThread when it changes to SM_RUN
static VOID StartRunning(VOID)
{
	// clear port2 status bits
	Chipset.cards_status &= ~(PORT2_PRESENT | PORT2_WRITE);
	// card detection off and timer running
	if ((Chipset.IORam[CARDCTL] & ECDT) == 0 && (Chipset.IORam[TIMER2_CTRL] & RUN) != 0)
	{
		BOOL bNINT2 = Chipset.IORam[SRQ1] == 0 && (Chipset.IORam[SRQ2] & LSRQ) == 0;
		BOOL bNINT  = (Chipset.IORam[CARDCTL] & SMP) == 0;

		// state of CDT2
		bNINT2 = bNINT2 && (Chipset.cards_status & (P2W|P2C)) != P2C;
		// state of CDT1
		bNINT  = bNINT  && (Chipset.cards_status & (P1W|P1C)) != P1C;

		IOBit(SRQ2,NINT2,bNINT2);
		IOBit(SRQ2,NINT,bNINT);
	}
	RomSwitch(Chipset.Bank_FF);				// select HP49G ROM bank and update memory mapping
	UpdateContrast(Chipset.contrast);
	// start display counter/update engine
	StartDisplay((BYTE)(((Chipset.IORam[LINECOUNT+1]<<4)|Chipset.IORam[LINECOUNT])&0x3F));
	StartTimers();
}

// a new 48GX as Emu48's NewDocument makes it; rom: 1 MB, a nibble a byte
int ref_new(const uint8_t *rom, uint32_t card_kb)
{
	free(pbyRom); free(Port0); free(Port1);
	dwRomSize = 0x100000;
	pbyRom = calloc(dwRomSize + 32, 1);
	memcpy(pbyRom, rom, dwRomSize);

	memset(&Chipset, 0, sizeof(Chipset));
	Chipset.type = 'G';
	Chipset.Port0Size = 128;
	Chipset.Port1Size = card_kb;
	Chipset.cards_status = card_kb ? 0xA : 0; // port1 writeable and plugged
	// 32 nibbles more, as in the port: an opcode fetch reads 21 nibbles
	Port0 = calloc(Chipset.Port0Size * 2048 + 32, 1);
	Port1 = card_kb ? calloc(card_kb * 2048 + 32, 1) : NULL;
	Chipset.IORam[LPE] = RST;				// set ReSeT bit at power on reset

	bInterrupt = FALSE;
	qwTime = 0; qwTimeFrac = 0; qwNextTick = TICK; qwSpeed = 1;
	bSleeping = FALSE;
	dwBeeperToggles = 0;
	bStarted = FALSE; bNINT2T1 = FALSE; bNINT2T2 = FALSE; dwT1Divider = T1_PERIOD;
	byVblRef = 0;
	tbr = 0; memset(cBuffer, 0, sizeof(cBuffer)); nRp = 0; dwBytesRead = 0;

	Map(0x00,0xFF);
	PCHANGED;
	StartRunning();
	return 0;
}

void ref_set_speed(uint32_t factor)
{
	qwSpeed = factor < 1 ? 1 : factor > 64 ? 64 : factor;
}

void ref_key(uint32_t out, uint32_t in, int pressed)
{
	KeyboardEvent(pressed != 0, out, in);
}

// ---- the state, as State in core/src/state.rs ----

typedef struct
{
	uint64_t cycles, time, time_frac, next_tick, speed;
	uint32_t pc, d0, d1, rstkp, rstk[8], kdn_cycles, bank_ff, io_base, t2;
	uint32_t boffset, lcounter, start1, start2, t1_divider, rx_read, rx_count, beeper_toggles;
	uint16_t out, in, crc, ir15x;
	int16_t loffset;
	uint8_t r[9][16], st[4], hst, p;
	uint8_t soft_int, shutdn, mode_dec, inte, intk, intd, carry, cards_status;
	uint8_t io_ram[64], io_cfig, modules[4][5], t1, shutdn_wake, keyboard_row[9], contrast;
	uint8_t interrupt, sleeping, timers_started, nint2_t1, nint2_t2, vbl_ref, rx_buffer[32];
} RefState;

void ref_state_layout(uint32_t *out)
{
	out[0] = sizeof(RefState);
	out[1] = offsetof(RefState, r);
	out[2] = offsetof(RefState, io_ram);
	out[3] = offsetof(RefState, rx_buffer);
}

static void get_module(uint8_t *m, BYTE base, BYTE size, BYTE end, BOOL cfig, BOOL cfg2)
{
	m[0] = base; m[1] = size; m[2] = end; m[3] = cfig != 0; m[4] = cfg2 != 0;
}

void ref_get_state(RefState *s)
{
	int i;
	memset(s, 0, sizeof(*s));
	s->cycles = Chipset.cycles;
	s->time = qwTime;
	s->time_frac = qwTimeFrac;
	s->next_tick = qwNextTick;
	s->speed = qwSpeed;
	s->pc = Chipset.pc;
	s->d0 = Chipset.d0;
	s->d1 = Chipset.d1;
	s->rstkp = Chipset.rstkp;
	memcpy(s->rstk, Chipset.rstk, sizeof(s->rstk));
	s->kdn_cycles = Chipset.dwKdnCycles;
	s->bank_ff = Chipset.Bank_FF;
	s->io_base = Chipset.IOBase;
	s->t2 = Chipset.t2;
	s->boffset = Chipset.boffset;
	s->lcounter = Chipset.lcounter;
	s->start1 = Chipset.start1;
	s->start2 = Chipset.start2;
	s->t1_divider = dwT1Divider;
	s->rx_read = nRp;
	s->rx_count = dwBytesRead;
	s->beeper_toggles = dwBeeperToggles;
	s->out = Chipset.out;
	s->in = Chipset.in;
	s->crc = Chipset.crc;
	s->ir15x = Chipset.IR15X;
	s->loffset = Chipset.loffset;
	memcpy(s->r[0], Chipset.A, 16);
	memcpy(s->r[1], Chipset.B, 16);
	memcpy(s->r[2], Chipset.C, 16);
	memcpy(s->r[3], Chipset.D, 16);
	memcpy(s->r[4], Chipset.R0, 16);
	memcpy(s->r[5], Chipset.R1, 16);
	memcpy(s->r[6], Chipset.R2, 16);
	memcpy(s->r[7], Chipset.R3, 16);
	memcpy(s->r[8], Chipset.R4, 16);
	memcpy(s->st, Chipset.ST, 4);
	s->hst = Chipset.HST;
	s->p = Chipset.P;
	s->soft_int = Chipset.SoftInt != 0;
	s->shutdn = Chipset.Shutdn != 0;
	s->mode_dec = Chipset.mode_dec != 0;
	s->inte = Chipset.inte != 0;
	s->intk = Chipset.intk != 0;
	s->intd = Chipset.intd != 0;
	s->carry = Chipset.carry != 0;
	s->cards_status = Chipset.cards_status;
	memcpy(s->io_ram, Chipset.IORam, 64);
	s->io_cfig = Chipset.IOCfig != 0;
	get_module(s->modules[0], Chipset.P0Base, Chipset.P0Size, Chipset.P0End, Chipset.P0Cfig, Chipset.P0Cfg2);
	get_module(s->modules[1], Chipset.BSBase, Chipset.BSSize, Chipset.BSEnd, Chipset.BSCfig, Chipset.BSCfg2);
	get_module(s->modules[2], Chipset.P1Base, Chipset.P1Size, Chipset.P1End, Chipset.P1Cfig, Chipset.P1Cfg2);
	get_module(s->modules[3], Chipset.P2Base, Chipset.P2Size, Chipset.P2End, Chipset.P2Cfig, Chipset.P2Cfg2);
	s->t1 = Chipset.t1;
	s->shutdn_wake = Chipset.bShutdnWake != 0;
	for (i = 0; i < 9; ++i) s->keyboard_row[i] = Chipset.Keyboard_Row[i];
	s->contrast = Chipset.contrast;
	s->interrupt = bInterrupt != 0;
	s->sleeping = bSleeping != 0;
	s->timers_started = bStarted != 0;
	s->nint2_t1 = bNINT2T1 != 0;
	s->nint2_t2 = bNINT2T2 != 0;
	s->vbl_ref = byVblRef;
	memcpy(s->rx_buffer, cBuffer, 32);
}

void ref_set_state(const RefState *s)
{
	int i;
	Chipset.cycles = s->cycles;
	qwTime = s->time;
	qwTimeFrac = s->time_frac;
	qwNextTick = s->next_tick;
	qwSpeed = s->speed;
	Chipset.pc = s->pc;
	Chipset.d0 = s->d0;
	Chipset.d1 = s->d1;
	Chipset.rstkp = s->rstkp;
	memcpy(Chipset.rstk, s->rstk, sizeof(s->rstk));
	Chipset.dwKdnCycles = s->kdn_cycles;
	Chipset.Bank_FF = s->bank_ff;
	Chipset.IOBase = s->io_base;
	Chipset.t2 = s->t2;
	Chipset.boffset = s->boffset;
	Chipset.lcounter = s->lcounter;
	Chipset.start1 = s->start1;
	Chipset.start2 = s->start2;
	dwT1Divider = s->t1_divider;
	nRp = (WORD) s->rx_read;
	dwBytesRead = s->rx_count;
	dwBeeperToggles = s->beeper_toggles;
	Chipset.out = s->out;
	Chipset.in = s->in;
	Chipset.crc = s->crc;
	Chipset.IR15X = s->ir15x;
	Chipset.loffset = s->loffset;
	memcpy(Chipset.A, s->r[0], 16);
	memcpy(Chipset.B, s->r[1], 16);
	memcpy(Chipset.C, s->r[2], 16);
	memcpy(Chipset.D, s->r[3], 16);
	memcpy(Chipset.R0, s->r[4], 16);
	memcpy(Chipset.R1, s->r[5], 16);
	memcpy(Chipset.R2, s->r[6], 16);
	memcpy(Chipset.R3, s->r[7], 16);
	memcpy(Chipset.R4, s->r[8], 16);
	memcpy(Chipset.ST, s->st, 4);
	Chipset.HST = s->hst;
	Chipset.P = s->p;
	Chipset.SoftInt = s->soft_int;
	Chipset.Shutdn = s->shutdn;
	Chipset.mode_dec = s->mode_dec;
	Chipset.inte = s->inte;
	Chipset.intk = s->intk;
	Chipset.intd = s->intd;
	Chipset.carry = s->carry;
	Chipset.cards_status = s->cards_status;
	memcpy(Chipset.IORam, s->io_ram, 64);
	Chipset.IOCfig = s->io_cfig;
	Chipset.P0Base = s->modules[0][0]; Chipset.P0Size = s->modules[0][1]; Chipset.P0End = s->modules[0][2];
	Chipset.P0Cfig = s->modules[0][3]; Chipset.P0Cfg2 = s->modules[0][4];
	Chipset.BSBase = s->modules[1][0]; Chipset.BSSize = s->modules[1][1]; Chipset.BSEnd = s->modules[1][2];
	Chipset.BSCfig = s->modules[1][3]; Chipset.BSCfg2 = s->modules[1][4];
	Chipset.P1Base = s->modules[2][0]; Chipset.P1Size = s->modules[2][1]; Chipset.P1End = s->modules[2][2];
	Chipset.P1Cfig = s->modules[2][3]; Chipset.P1Cfg2 = s->modules[2][4];
	Chipset.P2Base = s->modules[3][0]; Chipset.P2Size = s->modules[3][1]; Chipset.P2End = s->modules[3][2];
	Chipset.P2Cfig = s->modules[3][3]; Chipset.P2Cfg2 = s->modules[3][4];
	Chipset.t1 = s->t1;
	Chipset.bShutdnWake = s->shutdn_wake;
	for (i = 0; i < 9; ++i) Chipset.Keyboard_Row[i] = s->keyboard_row[i];
	Chipset.contrast = s->contrast;
	bInterrupt = s->interrupt;
	bSleeping = s->sleeping;
	bStarted = s->timers_started;
	bNINT2T1 = s->nint2_t1;
	bNINT2T2 = s->nint2_t2;
	byVblRef = s->vbl_ref;
	memcpy(cBuffer, s->rx_buffer, 32);
	PCHANGED;								// the field tables for the new P
	Map(0x00,0xFF);
}

uint8_t *ref_ram(void) { return Port0; }
uint8_t *ref_card(void) { return Port1; }

// where page i points to: 0 unmapped, 1 ROM, 2 RAM, 3 card, and the offset
void ref_map_entry(int write, uint32_t i, uint32_t *kind, uint32_t *offset)
{
	LPBYTE p = (write ? WMap : RMap)[i & 0xFF];
	*offset = 0;
	if (p == NULL) { *kind = 0; return; }
	if (p >= pbyRom && p < pbyRom + dwRomSize) { *kind = 1; *offset = (uint32_t) (p - pbyRom); return; }
	if (p >= Port0 && p < Port0 + Chipset.Port0Size * 2048) { *kind = 2; *offset = (uint32_t) (p - Port0); return; }
	if (Port1 && p >= Port1 && p < Port1 + Chipset.Port1Size * 2048) { *kind = 3; *offset = (uint32_t) (p - Port1); return; }
	*kind = 4;								// somewhere else: a bug
}
