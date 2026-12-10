//
//  FrnString.h
//  FerroUI.Native.OSX
//

#ifndef FrnString_h
#define FrnString_h

extern IFrnString* CreateFrnString(NSString* string);
extern IFrnStringArray* CreateFrnStringArray(NSArray<NSString*>* array);
extern IFrnStringArray* CreateFrnStringArray(NSArray<NSURL*>* array);
extern IFrnStringArray* CreateFrnStringArray(NSString* string);
extern IFrnString* CreateByteArray(void* data, int len);
extern NSString* GetNSStringAndRelease(IFrnString* s);
extern NSString* GetNSStringWithoutRelease(IFrnString* s);
// As the two above, but nil for a string without a buffer (an empty string of the framework) as
// well, for the callers where an empty text means none. A FerroUI addition.
extern NSString* GetNonEmptyNSStringAndRelease(IFrnString* s);
extern NSString* GetNonEmptyNSStringWithoutRelease(IFrnString* s);
extern NSArray<NSString*>* GetNSArrayOfStringsAndRelease(IFrnStringArray* array);
#endif /* FrnString_h */
