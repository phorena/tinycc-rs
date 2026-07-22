int printf(const char *, ...);

int main(void) {
    static struct item { int x; } a = {'A'}, b = {'B'};
    printf("a=%d b=%d indirect=%d value=%d\n",
           a.x, b.x, (*(1 ? &a : &b)).x, (1 ? a : b).x);
    int c = 0;
    printf("checks=%d %d %d %d %d\n",
           'A' == (*(1 ? &a : &b)).x,
           'A' == (1 ? a : b).x,
           'A' == (c ? b : a).x,
           'A' == (0 ? b : a).x,
           (c = 1, 'A' == (c ? a : b).x));
    printf("sizes=%d %d %d %d %d\n",
           sizeof(0 ? 'a' : c), sizeof(0 ? 'a' : 1.0),
           sizeof(0 ? 0.0 : 'a'), sizeof(0 ? 'a' : 1.0f),
           sizeof(0 ? 0.0 : 1.0f));
    return 0;
}
