// Fixed local macOS helper. Document bytes, page text and search terms are data only.
ObjC.import('CoreGraphics')
ObjC.import('ImageIO')
ObjC.import('PDFKit')
ObjC.import('Vision')

function raster(page, size) {
    const image = page.thumbnailOfSizeForBox($.NSMakeSize(size, size), 1)
    const source = $.CGImageSourceCreateWithData(image.TIFFRepresentation, $({}))
    return $.CGImageSourceCreateImageAtIndex(source, 0, $({}))
}

function recognize(image, region, language) {
    if (region) {
        const [x,y,w,h] = region
        const width = $.CGImageGetWidth(image), height = $.CGImageGetHeight(image)
        image = $.CGImageCreateWithImageInRect(image, $.CGRectMake(x*width,y*height,w*width,h*height))
    }
    const request = $.VNRecognizeTextRequest.alloc.init
    request.recognitionLevel = 0
    if (language) request.recognitionLanguages = $([language,'en-US'])
    else if (request.respondsToSelector('setAutomaticallyDetectsLanguage:')) request.automaticallyDetectsLanguage = true
    const handler = $.VNImageRequestHandler.alloc.initWithCGImageOptions(image, $({}))
    if (!handler.performRequestsError($([request]), Ref())) throw Error('OCR unavailable')
    const lines = []
    for (let i=0; i<Math.min(request.results.count,4000); ++i) {
        const observation = request.results.objectAtIndex(i)
        lines.push({text: ObjC.unwrap(observation.topCandidates(1).firstObject.string), box: observation.boundingBox})
    }
    return lines
}

function chooseDetail(lines, detail, find, hit, region) {
    const index = hit ? detail.findIndex(line => line.text.toLowerCase().includes(find)) : 0
    if (!detail.length || index < 0) return {lines, region: null}
    return {lines: detail.slice(index), region}
}

function run(args) {
    const doc = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(args[0]))
    const opt = JSON.parse(args[1])
    if (!doc || doc.isLocked || !doc.pageCount) throw Error('Unreadable PDF')
    const count = Number(doc.pageCount)
    if (opt.page > count) return JSON.stringify({count, error:'Page out of range'})
    const page = doc.pageAtIndex(opt.page-1)
    const find = (opt.find || '').toLowerCase()
    const language = /[а-яё]/i.test(find) ? 'ru-RU' : null
    let text = ObjC.unwrap(page.string) || ''
    let region = opt.region
    const ocr = !!region || opt.ocr || text.trim().length < 40
    if (ocr) {
        let lines = region ? [] : recognize(raster(page,5000), null, language)
        const hit = find && lines.find(line => line.text.toLowerCase().includes(find))
        if (hit) {
            const b = hit.box, cx = b.origin.x + b.size.width/2
            const width = Math.min(1,Math.max(0.165,b.size.width*3.7))
            const x = Math.max(0,Math.min(cx-width/2,1-width))
            const y = Math.max(0,1-b.origin.y-b.size.height-0.01)
            region = [x,y,width,Math.min(1-y,0.22)]
        }
        if (region) {
            const detail = recognize(raster(page,6000),region,language)
            const selected = chooseDetail(lines, detail, find, hit, region)
            lines = selected.lines
            region = selected.region
        }
        text = lines.map(l=>l.text).join('\n')
    }
    const pos = find ? text.toLowerCase().indexOf(find) : -1
    const start = Math.max(0,pos-400)
    return JSON.stringify({count,ocr,region,matched:pos>=0,partial:!!region||start>0||text.length>12000,
        text:text.slice(start,start+12000)})
}
