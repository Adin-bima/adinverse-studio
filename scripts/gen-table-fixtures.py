#!/usr/bin/env python3
"""Write tiny sample.xls (needs xlwt==1.3.0) and sample.ods (stdlib) fixtures.

usage: gen-table-fixtures.py <out-dir>
"""
import sys
import zipfile
from pathlib import Path

ROWS = [("Alpha", 10), ("Beta", 20), ("Gamma", 30)]
HEADER = ("nama", "jumlah", "tanggal")


def write_xls(out: Path) -> None:
    import datetime

    import xlwt

    wb = xlwt.Workbook()
    ws = wb.add_sheet("Data")
    for c, h in enumerate(HEADER):
        ws.write(0, c, h)
    date_style = xlwt.easyxf(num_format_str="YYYY-MM-DD")
    for r, (name, n) in enumerate(ROWS, start=1):
        ws.write(r, 0, name)
        ws.write(r, 1, n)
        ws.write(r, 2, datetime.date(2026, 11, 27), date_style)
    wb.save(str(out / "sample.xls"))


def ods_content() -> str:
    def s(v):
        return f'<table:table-cell office:value-type="string"><text:p>{v}</text:p></table:table-cell>'

    rows = ["<table:table-row>" + "".join(s(h) for h in HEADER) + "</table:table-row>"]
    for name, n in ROWS:
        rows.append(
            "<table:table-row>"
            + s(name)
            + f'<table:table-cell office:value-type="float" office:value="{n}"><text:p>{n}</text:p></table:table-cell>'
            + '<table:table-cell office:value-type="date" office:date-value="2026-11-27"><text:p>2026-11-27</text:p></table:table-cell>'
            + "</table:table-row>"
        )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>'
        '<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
        'xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" '
        'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2">'
        "<office:body><office:spreadsheet>"
        '<table:table table:name="Data">' + "".join(rows) + "</table:table>"
        '<table:table table:name="Kosong"><table:table-row><table:table-cell/></table:table-row></table:table>'
        "</office:spreadsheet></office:body></office:document-content>"
    )


def write_ods(out: Path) -> None:
    with zipfile.ZipFile(out / "sample.ods", "w") as z:
        z.writestr(
            zipfile.ZipInfo("mimetype"),
            "application/vnd.oasis.opendocument.spreadsheet",
            compress_type=zipfile.ZIP_STORED,
        )
        z.writestr("content.xml", ods_content(), compress_type=zipfile.ZIP_DEFLATED)
        z.writestr(
            "META-INF/manifest.xml",
            '<?xml version="1.0" encoding="UTF-8"?>'
            '<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">'
            '<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>'
            '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>'
            "</manifest:manifest>",
            compress_type=zipfile.ZIP_DEFLATED,
        )


if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    write_xls(out)
    write_ods(out)
