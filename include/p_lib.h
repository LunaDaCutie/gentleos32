/* lib/printf.c */
extern int vsnprintf(char *buf, size_t nbyte, const char *fmt, va_list va);
extern int snprintf(char *buf, size_t nbyte, const char *fmt, ...);
extern void krn_debug_printf(const char *fmt, ...);
