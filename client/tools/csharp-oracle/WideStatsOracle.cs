using System;
using System.Globalization;
using System.Text;

public static class WideStatsOracle
{
    public static void Main()
    {
        Console.OutputEncoding = Encoding.UTF8;
        long[] values = new long[]
        {
            0L,
            1L,
            -1L,
            999L,
            1000L,
            -1000L,
            999999L,
            1000000L,
            999999999L,
            1000000000L,
            99999999999L,
            -99999999999L,
            100000000000L,
            -100000000000L,
            100010000000L,
            100099999999L,
            100100000000L,
            1999999999999L,
            -1999999999999L,
            2000000000000L,
            -2000000000000L,
            long.MaxValue,
            long.MinValue + 1L
        };

        foreach (long v in values)
        {
            Console.WriteLine("EXACT|" + v.ToString(CultureInfo.InvariantCulture) + "|" + WideStats.FormatExact(v));
        }
        foreach (long v in values)
        {
            Console.WriteLine("COMPACT|" + v.ToString(CultureInfo.InvariantCulture) + "|Tỉ|" + WideStats.FormatCompact(v, "Tỉ"));
        }
        foreach (long v in new long[] { 0L, 99999999999L, 100000000000L, 1999999999999L, 2000000000000L })
        {
            Console.WriteLine("COMPACT|" + v.ToString(CultureInfo.InvariantCulture) + "| ty |" + WideStats.FormatCompact(v, " ty "));
        }

        double[,] bars = new double[,]
        {
            { 0, 0, 100 },
            { 0, 100, 100 },
            { -10, 100, 100 },
            { 50, -100, 100 },
            { 50, 100, 0 },
            { 50, 100, -10 },
            { double.NaN, 100, 100 },
            { 50, double.NaN, 100 },
            { 1, 3, 100 },
            { 2, 3, 100 },
            { 100, 100, 100 },
            { 150, 100, 100 },
            { 1000000000000d, 2000000000000d, 257 },
            { 1999999999999d, 2000000000000d, 257 },
            { 2000000000000d, 2000000000000d, 257 },
            { 2000000000001d, 2000000000000d, 257 }
        };
        for (int i = 0; i < bars.GetLength(0); i++)
        {
            double cur = bars[i, 0];
            double max = bars[i, 1];
            int w = (int)bars[i, 2];
            int px = WideStats.BarPixels(cur, max, w);
            Console.WriteLine(string.Format(CultureInfo.InvariantCulture, "BAR|{0:R}|{1:R}|{2}|{3}", cur, max, w, px));
        }
    }
}
