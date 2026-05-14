# -*- coding: utf-8 -*-
"""Generate Cozmio AI Box PDF using PyMuPDF HTML conversion."""

import fitz
import re
import os

def html_to_pdf_by_pages(html_path, output_path):
    """Convert HTML to multi-page PDF, using page-break directives."""

    with open(html_path, 'r', encoding='utf-8') as f:
        html_content = f.read()

    # Split HTML by page-break classes
    # We treat h1 headings as page breaks
    sections = re.split(r'(<div class="page-break">)', html_content)

    doc = fitz.open()
    page_num = 0

    # Process the full HTML in chunks based on content structure
    # Find all h1 elements (section headers) - they indicate new pages
    h1_pattern = re.compile(r'<h1[^>]*>.*?</h1>', re.DOTALL)

    # For simplicity, we'll just create 3 pages:
    # Page 1: Cover
    # Page 2: Sections 01-06
    # Page 3: Sections 07-11

    # Extract cover HTML
    cover_match = re.search(r'<div class="cover">.*?<div class="content">', html_content, re.DOTALL)
    content_match = re.search(r'<div class="content">.*?</div>\s*</body>', html_content, re.DOTALL)

    if not cover_match or not content_match:
        print("Could not parse HTML structure")
        return

    cover_html = cover_match.group(0)
    content_html = content_match.group(0)

    # Build proper HTML for each section
    def make_page(html_body):
        return f"""<!DOCTYPE html>
<html><head><meta charset="utf-8"/>
<style>
body {{ font-family: 'SimHei', 'Microsoft YaHei', sans-serif; font-size: 11pt; line-height: 1.6; margin: 20mm; }}
h1 {{ font-size: 18pt; color: #1a1a2e; border-bottom: 2pt solid #0f3460; padding-bottom: 6pt; }}
h2 {{ font-size: 14pt; color: #0f3460; margin: 16pt 0 8pt 0; }}
p {{ margin: 6pt 0; }}
ul {{ margin: 6pt 0; padding-left: 20pt; }}
li {{ margin: 3pt 0; }}
table {{ width: 100%; border-collapse: collapse; margin: 10pt 0; font-size: 10pt; }}
th {{ background: #f0f0f0; padding: 8pt; text-align: left; border: 1pt solid #ddd; }}
td {{ padding: 6pt 8pt; border: 1pt solid #ddd; }}
pre {{ background: #f5f5f5; border: 1pt solid #ddd; padding: 10pt; font-size: 9pt; overflow-x: auto; }}
strong {{ color: #1a1a2e; }}
</style>
</head><body>{html_body}</body></html>"""

    # Cover page
    page1 = doc.new_page(width=595, height=842)
    page1.insert_htmlbox(page1.rect, cover_html)

    # Content page - split into sections
    # Split content by h1 tags
    h1_splits = re.split(r'(<h1[^>]*>.*?</h1>)', content_html, maxsplit=10)

    current_content = ""
    page_count = 2
    section_count = 0

    for part in h1_splits:
        if re.match(r'<h1', part):
            section_count += 1
            if section_count >= 7 and current_content:
                # Create a new page with accumulated content
                page = doc.new_page(width=595, height=842)
                page.insert_htmlbox(page.rect, make_page(current_content))
                current_content = ""

        current_content += part

        if section_count >= 7:
            # This section completed, if we have enough content, flush
            if len(current_content) > 3000:
                page = doc.new_page(width=595, height=842)
                page.insert_htmlbox(page.rect, make_page(current_content))
                current_content = ""

    # Flush remaining content
    if current_content.strip():
        page = doc.new_page(width=595, height=842)
        page.insert_htmlbox(page.rect, make_page(current_content))

    doc.save(output_path)
    page_count = doc.page_count
    doc.close()
    print(f'PDF generated: {output_path} ({page_count} pages)')
    return output_path

if __name__ == '__main__':
    html_to_pdf_by_pages(
        'BP-Cozmio-AI-Box-Competition-styled.html',
        'BP-Cozmio-AI-Box-Competition.pdf'
    )