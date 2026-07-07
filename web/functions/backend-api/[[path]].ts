type PagesFunctionContext = {
  request: Request;
  params: Record<string, string | string[]>;
};

type PagesFunction = (context: PagesFunctionContext) => Promise<Response>;

export const onRequest: PagesFunction = async (context) => {
  const { request, params } = context;
  const url = new URL(request.url);
  
  // Construct the target URL on the server
  // We map /backend-api/... to http://47.76.116.209/api/...
  const path = (params.path as string[])?.join("/") || "";
  const targetUrl = `http://47.76.116.209:3002/api/${path}${url.search}`;

  console.log(`Proxying request to: ${targetUrl}`);

  // Forward the request to the server
  const response = await fetch(targetUrl, {
    method: request.method,
    headers: request.headers,
    body: request.body,
    redirect: "manual",
  });

  // Return the response back to the client
  return response;
};
