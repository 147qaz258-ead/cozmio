const fs = require('fs');
let html = fs.readFileSync('old_site.html', 'utf8');
let bodyMatch = html.match(/<body[^>]*>([\s\S]*?)<\/body>/);
if (!bodyMatch) throw new Error('No body found');
let body = bodyMatch[1];
// Extract main coz-page wrapper
let pageMatch = body.match(/<div class="?coz-page[^>]*>[\s\S]*?<\/div>\s*(?:<script|$)/);
if (!pageMatch) pageMatch = [body.replace(/<script[\s\S]*?<\/script>/g, '').replace(/<next-route-announcer>[\s\S]*?<\/next-route-announcer>/g, '')];

let jsx = pageMatch[0];

// Remove next injected stuff
jsx = jsx.replace(/<div hidden=""?><!--\$--><!--\/\$-->.*?<\/div>/, '');
jsx = jsx.replace(/<script[\s\S]*?<\/script>/g, '');
jsx = jsx.replace(/<next-route-announcer[\s\S]*?<\/next-route-announcer>/g, '');

// Convert attributes
jsx = jsx.replace(/class="/g, 'className="');
jsx = jsx.replace(/for="/g, 'htmlFor="');
jsx = jsx.replace(/stroke-width="/g, 'strokeWidth="');
jsx = jsx.replace(/stroke-linecap="/g, 'strokeLinecap="');
jsx = jsx.replace(/stroke-linejoin="/g, 'strokeLinejoin="');
jsx = jsx.replace(/fill-rule="/g, 'fillRule="');
jsx = jsx.replace(/clip-rule="/g, 'clipRule="');
jsx = jsx.replace(/<!--[\s\S]*?-->/g, '');

// Close self-closing tags
jsx = jsx.replace(/<(img|br|hr|input|path|circle|rect|line|polygon|polyline|use)([^>]*?)(?<!\/)>/g, '< />');

// Style attribute string to object (hacky, assuming no complex styles in this html)
// Actually we can just remove empty style=""
jsx = jsx.replace(/style=""/g, '');

// Fix any mismatched tags or attributes, e.g. tabindex
jsx = jsx.replace(/tabindex="/g, 'tabIndex="');

// Navigation: keep only Home and Desktop if specified, but user wants EXACT match.
// Let's just output the JSX.

const finalFile = \import Link from 'next/link';

export default function Page() {
  return (
    <>
      \
    </>
  );
}
\;

fs.writeFileSync('src/app/page.tsx', finalFile);
console.log('Done!');

