/** The request tabs in the order they appear on the request panel. */
export type RequestTab = 'xml' | 'headers' | 'raw';
/** The response tabs in the order they appear on the response panel. */
export type ResponseTab = 'xml' | 'headers' | 'raw';

export const REQUEST_TABS: RequestTab[] = ['xml', 'headers', 'raw'];
export const RESPONSE_TABS: ResponseTab[] = ['xml', 'headers', 'raw'];
// Both panels offer the same three views, so one label table covers them.
export const TAB_LABELS: Record<RequestTab | ResponseTab, string> = {
	xml: 'wsdl.tabXml',
	headers: 'wsdl.tabHeaders',
	raw: 'wsdl.tabRaw'
};
